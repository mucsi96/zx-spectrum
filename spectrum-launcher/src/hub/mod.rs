//! The LEGO Technic hubs that are connected over Bluetooth. A thread does the
//! talking, so the menu never waits for a hub.

mod lwp3;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bluer::gatt::{CharacteristicReader, WriteOp};
use bluer::gatt::remote::{Characteristic, CharacteristicWriteRequest};
use bluer::{
    Adapter, AdapterEvent, Address, Device, DiscoveryFilter, DiscoveryTransport, Session, Uuid,
};
use futures::stream::{BoxStream, StreamExt};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, interval, sleep};

pub use lwp3::Part;
use lwp3::{Event, PORTS};

/// LEGO's number among the makers of Bluetooth devices.
const LEGO: u16 = 0x0397;
const SERVICE: Uuid = Uuid::from_u128(0x00001623_1212_EFDE_1623_785FEABCD123);
const CHARACTERISTIC: Uuid = Uuid::from_u128(0x00001624_1212_EFDE_1623_785FEABCD123);

/// How often to look whether Bluetooth still works.
const CHECK_EVERY: Duration = Duration::from_secs(2);
/// How long to wait before trying Bluetooth again.
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// A hub that wasn't heard for this long was switched off. During a search,
/// Bluetooth pauses for about 5 seconds again and again.
const OFF_AFTER: Duration = Duration::from_secs(10);

/// As many as the menu has room for.
pub const MAX_HUBS: usize = 5;

/// How many speeds a port has in each direction. The last one is full power.
pub const TOP_SPEED: i8 = 6;

pub type Id = Address;

/// What the menu shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub bluetooth_works: bool,
    /// In the order they were connected.
    pub hubs: Vec<Hub>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hub {
    pub id: Id,
    pub name: String,
    /// In percent, once the hub has told it.
    pub battery: Option<u8>,
    /// What is plugged into A to D.
    pub ports: [Option<Port>; PORTS],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    pub part: Part,
    /// From -TOP_SPEED to TOP_SPEED. It stands still at 0.
    pub speed: i8,
}

/// What happened to the hub with this name.
#[derive(Debug, PartialEq)]
pub enum News {
    Connected(String),
    /// Not because he asked for it.
    Lost(String),
}

pub struct Hubs {
    shared: Arc<Shared>,
    search: watch::Sender<bool>,
    disconnect: mpsc::UnboundedSender<Id>,
}

impl Hubs {
    pub fn start() -> Self {
        let shared = Arc::new(Shared::default());
        let (search, searching) = watch::channel(false);
        let (disconnect, to_disconnect) = mpsc::unbounded_channel();
        let worker = Worker { shared: shared.clone(), searching, to_disconnect };
        std::thread::spawn(move || {
            // Without it, the menu says that Bluetooth doesn't work.
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build()
            {
                runtime.block_on(worker.work());
            }
        });
        Self { shared, search, disconnect }
    }

    /// Connects every Technic hub that is switched on, or no more new ones.
    pub fn search(&self, on: bool) {
        self.search.send_if_modified(|searching| std::mem::replace(searching, on) != on);
    }

    /// Ends the connection. The hub isn't connected again until it was off.
    pub fn disconnect(&self, hub: Id) {
        // It only fails without the thread, and then no hub is connected.
        let _ = self.disconnect.send(hub);
    }

    /// Runs what is plugged into this port, from -TOP_SPEED to TOP_SPEED.
    pub fn run(&self, hub: Id, port: usize, speed: i8) {
        self.shared.run(hub, port, speed);
    }

    pub fn stop_all(&self) {
        self.shared.stop_all();
    }

    pub fn state(&self) -> State {
        self.shared.state.borrow().clone()
    }

    pub fn take_news(&self) -> Vec<News> {
        std::mem::take(&mut self.shared.news.lock().unwrap())
    }
}

#[derive(Default)]
struct Shared {
    /// Also wakes the connections, which send the hubs what changed.
    state: watch::Sender<State>,
    news: Mutex<Vec<News>>,
}

impl Shared {
    fn tell(&self, news: News) {
        self.news.lock().unwrap().push(news);
    }

    fn connected(&self, id: Id, name: String) {
        self.tell(News::Connected(name.clone()));
        let hub = Hub { id, name, battery: None, ports: [None; PORTS] };
        self.state.send_modify(|state| state.hubs.push(hub));
    }

    fn hear(&self, id: Id, event: Event) {
        self.change(id, |hub| hub.hear(event));
    }

    fn run(&self, id: Id, port: usize, speed: i8) {
        self.change(id, |hub| {
            // It can have been unplugged since he saw it.
            if let Some(port) = &mut hub.ports[port] {
                port.speed = speed;
            }
        });
    }

    fn stop_all(&self) {
        self.state.send_modify(|state| {
            let ports = state.hubs.iter_mut().flat_map(|hub| &mut hub.ports).flatten();
            ports.for_each(|port| port.speed = 0);
        });
    }

    /// Does nothing if the hub isn't there any more.
    fn change(&self, id: Id, change: impl FnOnce(&mut Hub)) {
        self.state.send_modify(|state| {
            if let Some(hub) = state.hubs.iter_mut().find(|hub| hub.id == id) {
                change(hub);
            }
        });
    }

    /// The next command for this hub, which knows the speeds in `sent`.
    fn unsent(&self, id: Id, sent: &Speeds) -> Option<(usize, i8)> {
        let state = self.state.borrow();
        state.hubs.iter().find(|hub| hub.id == id)?.unsent(sent)
    }

    /// Returns the hub if it was still there.
    fn remove(&self, id: Id) -> Option<Hub> {
        let mut removed = None;
        self.state.send_modify(|state| {
            let index = state.hubs.iter().position(|hub| hub.id == id);
            removed = index.map(|index| state.hubs.remove(index));
        });
        removed
    }

    fn bluetooth_stopped(&self) {
        let State { hubs, .. } = self.state.send_replace(State::default());
        hubs.into_iter().for_each(|hub| self.tell(News::Lost(hub.name)));
    }
}

impl Hub {
    fn hear(&mut self, event: Event) {
        match event {
            Event::PluggedIn(port, part) => self.ports[port] = Some(Port { part, speed: 0 }),
            Event::Unplugged(port) => self.ports[port] = None,
            Event::Battery(percent) => self.battery = Some(percent),
        }
    }

    fn unsent(&self, sent: &Speeds) -> Option<(usize, i8)> {
        self.ports.iter().zip(sent).enumerate().find_map(|(index, (port, sent))| {
            let speed = port.as_ref()?.speed;
            (*sent != Some(speed)).then_some((index, speed))
        })
    }
}

/// The speeds a hub was told last. `None` where it isn't known what runs.
type Speeds = [Option<i8>; PORTS];

/// In percent of full power.
fn power(speed: i8) -> i8 {
    (f32::from(speed) * 100.0 / f32::from(TOP_SPEED)).round() as i8
}

/// The hubs he disconnected, and when each was last heard. They would be
/// connected again at once, because they go on advertising until they are off.
#[derive(Default)]
struct Disconnected(HashMap<Id, Instant>);

impl Disconnected {
    fn add(&mut self, id: Id, now: Instant) {
        self.0.insert(id, now);
    }

    /// Nothing was heard while there was no search, so that doesn't count.
    fn search_starts(&mut self, now: Instant) {
        self.0.values_mut().for_each(|heard| *heard = now);
    }

    /// Whether the hub that is heard now has been on since he disconnected it.
    fn is_still_on(&mut self, id: Id, now: Instant) -> bool {
        match self.0.get_mut(&id) {
            Some(heard) if now - *heard < OFF_AFTER => {
                *heard = now;
                true
            }
            Some(_) => {
                self.0.remove(&id);
                false
            }
            None => false,
        }
    }
}

struct Worker {
    shared: Arc<Shared>,
    searching: watch::Receiver<bool>,
    to_disconnect: mpsc::UnboundedReceiver<Id>,
}

impl Worker {
    async fn work(mut self) {
        loop {
            // Why it doesn't work makes no difference for him.
            let _ = self.use_bluetooth().await;
            self.shared.bluetooth_stopped();
            sleep(RETRY_AFTER).await;
        }
    }

    /// Returns when Bluetooth doesn't work, or not any more.
    async fn use_bluetooth(&mut self) -> bluer::Result<()> {
        let adapter = Session::new().await?.default_adapter().await?;
        let filter = DiscoveryFilter {
            uuids: HashSet::from([SERVICE]),
            transport: DiscoveryTransport::Le,
            // Without it, a hub is heard only once.
            duplicate_data: true,
            ..Default::default()
        };
        adapter.set_discovery_filter(filter).await?;

        let mut connections = Connections::default();
        // Bluetooth keeps them connected when the menu is started again.
        for id in adapter.device_addresses().await? {
            let device = adapter.device(id)?;
            if connections.have_room()
                && device.is_connected().await.unwrap_or(false)
                && is_technic_hub(&device).await
            {
                self.connect(&mut connections, device);
            }
        }

        let mut disconnected = Disconnected::default();
        let mut found: Option<BoxStream<AdapterEvent>> = None;
        let mut check = interval(CHECK_EVERY);
        loop {
            tokio::select! {
                _ = check.tick() => {
                    if !adapter.is_powered().await? {
                        return Ok(());
                    }
                    self.shared.state.send_modify(|state| state.bluetooth_works = true);
                }
                _ = self.searching.changed() => {}
                event = next(&mut found) => match event {
                    Some(AdapterEvent::DeviceAdded(id)) => {
                        let device = adapter.device(id)?;
                        if !connections.ids.contains(&id)
                            && is_heard(&device).await
                            && is_technic_hub(&device).await
                            && !disconnected.is_still_on(id, Instant::now())
                            // Last, so what is heard counts for the line before
                            // even without room.
                            && connections.have_room()
                        {
                            self.connect(&mut connections, device);
                        }
                        continue;
                    }
                    Some(_) => continue,
                    // The next check starts it again.
                    None => {
                        found = None;
                        continue;
                    }
                },
                Some(id) = self.to_disconnect.recv() => {
                    disconnected.add(id, Instant::now());
                    self.shared.remove(id);
                    // If it fails, the connection has ended already.
                    let _ = adapter.device(id)?.disconnect().await;
                    continue;
                }
                Some(ended) = connections.tasks.join_next() => {
                    if let Ok(id) = ended {
                        connections.ids.remove(&id);
                    }
                    continue;
                }
            }
            // After a check, or when the search was switched on or off.
            let searching = *self.searching.borrow();
            if !searching {
                found = None;
            } else if found.is_none() {
                disconnected.search_starts(Instant::now());
                found = search(&adapter).await.ok();
            }
        }
    }

    fn connect(&self, connections: &mut Connections, device: Device) {
        connections.ids.insert(device.address());
        let connection =
            Connection { device, shared: self.shared.clone(), searching: self.searching.clone() };
        connections.tasks.spawn(connection.keep());
    }
}

async fn search(adapter: &Adapter) -> bluer::Result<BoxStream<'static, AdapterEvent>> {
    Ok(adapter.discover_devices_with_changes().await?.boxed())
}

/// Waits forever without a search.
async fn next(found: &mut Option<BoxStream<'_, AdapterEvent>>) -> Option<AdapterEvent> {
    match found {
        Some(found) => found.next().await,
        None => std::future::pending().await,
    }
}

/// A search also returns devices from an earlier one, which can be off by now.
async fn is_heard(device: &Device) -> bool {
    matches!(device.rssi().await, Ok(Some(_)))
}

async fn is_technic_hub(device: &Device) -> bool {
    match device.manufacturer_data().await {
        Ok(Some(data)) => data.get(&LEGO).is_some_and(|data| lwp3::is_technic_hub(data)),
        _ => false,
    }
}

/// The hubs that are connected or about to be.
#[derive(Default)]
struct Connections {
    ids: HashSet<Id>,
    /// Each returns its hub when the connection has ended.
    tasks: JoinSet<Id>,
}

impl Connections {
    fn have_room(&self) -> bool {
        self.ids.len() < MAX_HUBS
    }
}

struct Connection {
    device: Device,
    shared: Arc<Shared>,
    searching: watch::Receiver<bool>,
}

impl Connection {
    async fn keep(mut self) -> Id {
        let id = self.device.address();
        if self.connect().await {
            if let Ok((characteristic, messages)) = self.open().await {
                self.talk(&characteristic, messages).await;
            }
        }
        // Also cancels an attempt that is still going on.
        let _ = self.device.disconnect().await;
        if let Some(hub) = self.shared.remove(id) {
            self.shared.tell(News::Lost(hub.name));
        }
        // What Bluetooth reports about the end of the connection is no sign
        // that the hub is on, so it isn't looked at yet.
        sleep(Duration::from_secs(1)).await;
        id
    }

    /// Gives up when the search ends, so he can use the hub with the LEGO app.
    async fn connect(&mut self) -> bool {
        if self.device.is_connected().await.unwrap_or(false) {
            return true;
        }
        tokio::select! {
            connected = self.device.connect() => connected.is_ok(),
            _ = self.searching.wait_for(|searching| !searching) => false,
        }
    }

    async fn open(&self) -> bluer::Result<(Characteristic, CharacteristicReader)> {
        let characteristic = self.characteristic().await?;
        // The hub reports what is plugged in as soon as someone listens. Unlike
        // `notify`, this misses nothing.
        let messages = characteristic.notify_io().await?;
        for command in [lwp3::SUBSCRIBE_TO_BATTERY, lwp3::REQUEST_BATTERY] {
            send(&characteristic, &command).await?;
        }
        let name = self.device.name().await?.unwrap_or_else(|| "Technic Hub".into());
        self.shared.connected(self.device.address(), name);
        Ok((characteristic, messages))
    }

    async fn characteristic(&self) -> bluer::Result<Characteristic> {
        for service in self.device.services().await? {
            if service.uuid().await? != SERVICE {
                continue;
            }
            for characteristic in service.characteristics().await? {
                if characteristic.uuid().await? == CHARACTERISTIC {
                    return Ok(characteristic);
                }
            }
        }
        Err(bluer::Error { kind: bluer::ErrorKind::NotFound, message: String::new() })
    }

    /// Returns when the connection has ended.
    async fn talk(&self, characteristic: &Characteristic, messages: CharacteristicReader) {
        let id = self.device.address();
        let mut state = self.shared.state.subscribe();
        let mut sent = Speeds::default();
        loop {
            // Looked up again before each command, so a stop is never kept waiting.
            if let Some((port, speed)) = self.shared.unsent(id, &sent) {
                if send(characteristic, &lwp3::run(port, power(speed))).await.is_err() {
                    return;
                }
                sent[port] = Some(speed);
                continue;
            }
            tokio::select! {
                message = messages.recv() => {
                    let Ok(message) = message else { return };
                    if message.is_empty() {
                        return;
                    }
                    let Some(event) = lwp3::parse(&message) else { continue };
                    if let Event::PluggedIn(port, _) = event {
                        sent[port] = None;
                    }
                    self.shared.hear(id, event);
                }
                _ = state.changed() => {}
            }
        }
    }
}

async fn send(characteristic: &Characteristic, command: &[u8]) -> bluer::Result<()> {
    let request = CharacteristicWriteRequest { op_type: WriteOp::Request, ..Default::default() };
    characteristic.write_ext(command, &request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: Id = Address::new([1; 6]);

    #[test]
    fn follows_what_the_hub_reports() {
        let shared = Shared::default();
        shared.connected(HUB, "Kran".into());
        for event in [
            Event::PluggedIn(0, Part::LargeMotor),
            Event::PluggedIn(2, Part::Light),
            Event::Battery(80),
            Event::Unplugged(0),
        ] {
            shared.hear(HUB, event);
        }
        let ports = [None, None, Some(Port { part: Part::Light, speed: 0 }), None];
        let hub = Hub { id: HUB, name: "Kran".into(), battery: Some(80), ports };
        assert_eq!(shared.state.borrow().hubs, [hub]);
    }

    /// The commands a hub gets until it knows everything.
    fn send_all(shared: &Shared, id: Id, sent: &mut Speeds) -> Vec<(usize, i8)> {
        std::iter::from_fn(|| {
            let (port, speed) = shared.unsent(id, sent)?;
            sent[port] = Some(speed);
            Some((port, speed))
        })
        .collect()
    }

    #[test]
    fn sends_each_hub_what_changed() {
        let other = Id::new([2; 6]);
        let shared = Shared::default();
        let (mut sent, mut sent_to_other) = Default::default();
        for id in [HUB, other] {
            shared.connected(id, "Kran".into());
            shared.hear(id, Event::PluggedIn(0, Part::LargeMotor));
        }
        shared.hear(HUB, Event::PluggedIn(2, Part::Light));
        // Something can still run from before the menu was started.
        assert_eq!(send_all(&shared, HUB, &mut sent), [(0, 0), (2, 0)]);
        assert_eq!(send_all(&shared, other, &mut sent_to_other), [(0, 0)]);

        shared.run(HUB, 0, 3);
        shared.run(HUB, 2, -6);
        shared.run(other, 0, 1);
        // Nothing is plugged in there.
        shared.run(HUB, 1, 1);
        assert_eq!(send_all(&shared, HUB, &mut sent), [(0, 3), (2, -6)]);
        assert_eq!(send_all(&shared, HUB, &mut sent), []);
        assert_eq!(send_all(&shared, other, &mut sent_to_other), [(0, 1)]);

        // Only the last speed counts, so a stop isn't kept waiting.
        shared.run(HUB, 0, 4);
        shared.run(HUB, 0, 5);
        shared.stop_all();
        assert_eq!(send_all(&shared, HUB, &mut sent), [(0, 0), (2, 0)]);
        assert_eq!(send_all(&shared, other, &mut sent_to_other), [(0, 0)]);
    }

    #[test]
    fn a_motor_that_is_plugged_in_later_stands_still() {
        let shared = Shared::default();
        shared.connected(HUB, "Kran".into());
        shared.hear(HUB, Event::PluggedIn(0, Part::LargeMotor));
        shared.run(HUB, 0, 3);
        shared.hear(HUB, Event::Unplugged(0));
        shared.run(HUB, 0, 4);
        shared.hear(HUB, Event::PluggedIn(0, Part::SmallMotor));
        let port = shared.state.borrow().hubs[0].ports[0];
        assert_eq!(port, Some(Port { part: Part::SmallMotor, speed: 0 }));
    }

    #[test]
    fn the_last_speed_is_full_power() {
        let powers = [0, 17, 33, 50, 67, 83, 100];
        for (speed, percent) in (0..=TOP_SPEED).zip(powers) {
            assert_eq!(power(speed), percent, "{speed}");
            assert_eq!(power(-speed), -percent, "-{speed}");
        }
    }

    #[test]
    fn connects_at_most_five_hubs() {
        let mut connections = Connections::default();
        for number in 1..=5 {
            assert!(connections.have_room(), "{number}");
            connections.ids.insert(Id::new([number; 6]));
        }
        assert!(!connections.have_room());
        // One of them goes.
        connections.ids.remove(&Id::new([2; 6]));
        assert!(connections.have_room());
    }

    #[test]
    fn a_disconnected_hub_stays_away_until_it_was_off() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut disconnected = Disconnected::default();
        assert!(!disconnected.is_still_on(HUB, at(0)));
        disconnected.add(HUB, at(0));
        for seconds in [1, 7, 14] {
            assert!(disconnected.is_still_on(HUB, at(seconds)), "{seconds}");
        }
        // The page was closed for a while.
        disconnected.search_starts(at(100));
        assert!(disconnected.is_still_on(HUB, at(101)));
        // Off and on again.
        assert!(!disconnected.is_still_on(HUB, at(111)));
        assert!(!disconnected.is_still_on(HUB, at(112)));
    }
}
