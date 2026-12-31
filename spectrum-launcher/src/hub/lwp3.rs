//! The messages of the LEGO Wireless Protocol 3 that the menu needs, as bytes.
//! The numbers of the newer motors and of the Technic hub itself aren't in LEGO's
//! document; they are the ones that open-source projects agree on.

/// How many ports have a socket, called A to D. Parts inside the hub have higher numbers.
pub const PORTS: usize = 4;

/// Asks for every change of the battery level from now on.
pub const SUBSCRIBE_TO_BATTERY: [u8; 5] = [0x05, 0x00, 0x01, 0x06, 0x02];
/// Asks for the battery level once.
pub const REQUEST_BATTERY: [u8; 5] = [0x05, 0x00, 0x01, 0x06, 0x05];

/// What can be plugged into a port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    SmallMotor,
    MediumMotor,
    LargeMotor,
    ExtraLargeMotor,
    TrainMotor,
    Light,
    ColorSensor,
    DistanceSensor,
    ForceSensor,
    Unknown,
}

/// What a hub reports. A port is below `PORTS`.
#[derive(Debug, PartialEq)]
pub enum Event {
    PluggedIn(usize, Part),
    Unplugged(usize),
    /// In percent.
    Battery(u8),
}

/// Understands a message from the hub, or returns `None` if it is damaged or
/// about something else.
pub fn parse(message: &[u8]) -> Option<Event> {
    // The first byte is the length. The second one is always 0.
    let (&length, rest) = message.split_first()?;
    if usize::from(length) != message.len() {
        return None;
    }
    match *rest {
        [_, 0x04, port, 0x00] => Some(Event::Unplugged(socket(port)?)),
        // After the type come 8 bytes with the versions of the part.
        [_, 0x04, port, 0x01, low, high, _, _, _, _, _, _, _, _] => {
            Some(Event::PluggedIn(socket(port)?, part(u16::from_le_bytes([low, high]))))
        }
        [_, 0x01, 0x06, 0x06, percent] => Some(Event::Battery(percent)),
        _ => None,
    }
}

fn socket(port: u8) -> Option<usize> {
    Some(usize::from(port)).filter(|port| *port < PORTS)
}

fn part(number: u16) -> Part {
    match number {
        0x41 => Part::SmallMotor,
        0x01 | 0x26 | 0x30 | 0x4B => Part::MediumMotor,
        0x2E | 0x31 | 0x4C => Part::LargeMotor,
        0x2F => Part::ExtraLargeMotor,
        0x02 => Part::TrainMotor,
        0x08 => Part::Light,
        0x25 | 0x3D => Part::ColorSensor,
        0x3E => Part::DistanceSensor,
        0x3F => Part::ForceSensor,
        _ => Part::Unknown,
    }
}

/// Runs a port with this power, from -100 to 100. 0 stops it.
#[cfg_attr(not(test), expect(dead_code, reason = "the keys that drive a port come next"))]
pub fn run(port: usize, power: i8) -> [u8; 8] {
    let [power] = power.to_le_bytes();
    [0x08, 0x00, 0x81, port as u8, 0x11, 0x51, 0x00, power]
}

/// Whether a device that advertises this data of LEGO's is a Technic hub.
pub fn is_technic_hub(data: &[u8]) -> bool {
    // The state of the button comes first.
    data.get(1) == Some(&0x80)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugged_in(port: u8, number: u16) -> Vec<u8> {
        let [low, high] = number.to_le_bytes();
        vec![0x0F, 0, 0x04, port, 0x01, low, high, 0, 0, 0, 0x10, 0, 0, 0, 0x10]
    }

    #[test]
    fn understands_what_the_hub_reports() {
        for (message, event) in [
            (plugged_in(0, 0x2E), Event::PluggedIn(0, Part::LargeMotor)),
            (plugged_in(1, 0x2F), Event::PluggedIn(1, Part::ExtraLargeMotor)),
            (plugged_in(2, 0x4B), Event::PluggedIn(2, Part::MediumMotor)),
            (plugged_in(3, 0x08), Event::PluggedIn(3, Part::Light)),
            (plugged_in(0, 0x7F), Event::PluggedIn(0, Part::Unknown)),
            // The high byte counts too.
            (plugged_in(0, 0x012E), Event::PluggedIn(0, Part::Unknown)),
            (vec![0x05, 0, 0x04, 0, 0x00], Event::Unplugged(0)),
            (vec![0x05, 0, 0x04, 3, 0x00], Event::Unplugged(3)),
            (vec![0x06, 0, 0x01, 0x06, 0x06, 0], Event::Battery(0)),
            (vec![0x06, 0, 0x01, 0x06, 0x06, 100], Event::Battery(100)),
        ] {
            assert_eq!(parse(&message), Some(event), "{message:02X?}");
        }
    }

    #[test]
    fn ignores_everything_else() {
        let cut_off = plugged_in(0, 0x2E)[..9].to_vec();
        let mut wrongly_short = cut_off.clone();
        wrongly_short[0] = 9;
        for message in [
            vec![],
            vec![0x05],
            cut_off,
            wrongly_short,
            [plugged_in(0, 0x2E), vec![0]].concat(),
            vec![0x05, 0, 0x01, 0x06, 0x06],
            // Inside the hub: its light, and a sensor that is "unplugged".
            plugged_in(0x32, 0x17),
            plugged_in(4, 0x2E),
            vec![0x05, 0, 0x04, 0x3B, 0x00],
            // Two ports joined to a virtual one.
            vec![0x09, 0, 0x04, 0x10, 0x02, 0x2E, 0, 0, 1],
            // The name of the hub, an error, and that a command was carried out.
            vec![0x08, 0, 0x01, 0x01, 0x06, b'H', b'u', b'b'],
            vec![0x05, 0, 0x05, 0x81, 0x06],
            vec![0x05, 0, 0x82, 0x00, 0x0A],
        ] {
            assert_eq!(parse(&message), None, "{message:02X?}");
        }
    }

    #[test]
    fn runs_a_port_in_both_directions() {
        for (port, power, end) in [
            (0, 100, [0x00, 0x11, 0x51, 0x00, 0x64]),
            (1, 17, [0x01, 0x11, 0x51, 0x00, 0x11]),
            (2, 0, [0x02, 0x11, 0x51, 0x00, 0x00]),
            (3, -1, [0x03, 0x11, 0x51, 0x00, 0xFF]),
            (0, -100, [0x00, 0x11, 0x51, 0x00, 0x9C]),
        ] {
            assert_eq!(run(port, power)[..3], [0x08, 0x00, 0x81]);
            assert_eq!(run(port, power)[3..], end, "{port} {power}");
        }
    }

    #[test]
    fn recognizes_a_technic_hub() {
        assert!(is_technic_hub(&[0x00, 0x80, 0x06, 0x00, 0x41, 0x00]));
        // The hub of a train, and nothing at all.
        assert!(!is_technic_hub(&[0x00, 0x41, 0x06, 0x00, 0x41, 0x00]));
        assert!(!is_technic_hub(&[]));
    }
}
