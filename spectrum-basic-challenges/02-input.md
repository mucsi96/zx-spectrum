# Challenge 2: INPUT — Der Spectrum stellt Fragen!

Mit **INPUT** sagst du dem Spectrum:
**„Warte! Lass den Menschen etwas eintippen!"**

Das Eingetippte steckt der Spectrum in eine **Kiste mit einem Namen**.
Danach kann er es mit PRINT wieder herausholen.

Es gibt zwei Sorten von Kisten:

- `N` — eine Kiste für **Zahlen** (nur ein Buchstabe als Name)
- `N$` — eine Kiste für **Wörter** (Buchstabe + Dollarzeichen)

Das `$` ist das Geheimzeichen für „hier passt ein WORT hinein".

> **Tasten-Tipp:** INPUT wohnt auf der Taste **I**.
> Das `$` bekommst du mit **SYMBOL SHIFT** + **4**.
> Wenn der Spectrum auf ein WORT wartet, zeigt er unten schon `""` an —
> einfach lostippen und ENTER drücken!

---

## Beispiele — lies und staune

### Beispiel 1: Der Spectrum lernt deinen Namen

```
10 PRINT "WIE HEISST DU?"
20 INPUT N$
30 PRINT "HALLO ";N$;"!"
```

Wenn du beim Ausprobieren `MIA` eintippst, zeigt der Bildschirm:

```
WIE HEISST DU?
HALLO MIA!
```

Zeile 20 wartet, bis du etwas tippst, und steckt es in die Kiste `N$`.
Zeile 30 holt es wieder heraus — mit dem Klebe-Trick aus Challenge 1!

### Beispiel 2: Zahlen verdoppeln

```
10 PRINT "DEINE LIEBLINGSZAHL?"
20 INPUT Z
30 PRINT "DOPPELT SO VIEL IST:"
40 PRINT Z*2
```

Wenn du `7` eintippst:

```
DEINE LIEBLINGSZAHL?
DOPPELT SO VIEL IST:
14
```

Die Zahl liegt in der Kiste `Z` — und der Spectrum kann damit rechnen!

---

## Rätsel — was schreibt der Spectrum?

Bei jedem Rätsel steht, was eingetippt wird. Was zeigt der Bildschirm dann?

### Rätsel 1

```
10 PRINT "WER IST DA?"
20 INPUT N$
30 PRINT "GUTEN TAG ";N$
```

Eingetippt wird: `BELLA`

_________________________________

_________________________________

### Rätsel 2

```
10 INPUT A
20 PRINT A+10
```

Eingetippt wird: `5`

_________________________________

### Rätsel 3 — das Lach-Programm

```
10 INPUT W$
20 PRINT W$;W$;W$
```

Eingetippt wird: `HA`

_________________________________

### Rätsel 4 — zwei Fragen hintereinander

```
10 INPUT X
20 INPUT Y
30 PRINT X+Y
```

Eingetippt wird: zuerst `4`, dann `3`

_________________________________

### Rätsel 5 — Achtung, gemein!

```
10 INPUT Z
20 PRINT "Z"
```

Eingetippt wird: `99`

_________________________________

(Denk an Challenge 1: Was machen die Anführungszeichen?)

---

## Abtipp-Programm: Die Quatsch-Geschichte

Der Spectrum fragt dich vier Sachen — und baut daraus eine verrückte
Geschichte. Tipp bei den Fragen irgendetwas Lustiges ein!

```
 10 PRINT "WIR BAUEN EINE GESCHICHTE!"
 20 PRINT "EIN TIER?"
 30 INPUT T$
 40 PRINT "EIN NAME?"
 50 INPUT N$
 60 PRINT "EINE ZAHL?"
 70 INPUT Z
 80 PRINT "EIN ESSEN?"
 90 INPUT E$
100 PRINT
110 PRINT N$;" HAT EIN ";T$
120 PRINT "ES FRISST JEDEN TAG"
130 PRINT Z;" TELLER ";E$
140 PRINT "WAS FUER EIN TIER!"
```

### Experimente

- Lass RUN mehrmals laufen und tipp jedes Mal etwas anderes ein.
- Erfinde eine fünfte Frage (zum Beispiel „EINE FARBE?" in `F$`)
  und bau sie in die Geschichte ein.
- Vertausche mal `T$` und `N$` in Zeile 110. Was passiert?
