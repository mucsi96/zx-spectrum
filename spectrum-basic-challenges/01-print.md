# Challenge 1: PRINT — Der Spectrum schreibt!

Mit **PRINT** sagst du dem ZX Spectrum:
**„Schreib etwas auf den Bildschirm!"**

Es gibt zwei Sorten von Sachen, die er schreiben kann:

- **Text** — der muss in Anführungszeichen stehen: `"HALLO"`.
  Der Spectrum schreibt ihn genau so ab, Buchstabe für Buchstabe.
- **Zahlen und Rechnungen** — die stehen OHNE Anführungszeichen: `3+4`.
  Der Spectrum rechnet sie erst aus und schreibt das Ergebnis!

> **Tasten-Tipp:** Du musst PRINT nicht buchstabieren!
> Drück am Zeilenanfang einfach die Taste **P** — schwupps, steht da PRINT.
> Die Anführungszeichen `"` bekommst du mit **SYMBOL SHIFT** + **P**.

---

## Beispiele — lies und staune

### Beispiel 1: Text schreiben

```
10 PRINT "HALLO!"
20 PRINT "ICH BIN EIN ZX SPECTRUM"
```

Das zeigt der Bildschirm (jedes PRINT macht eine neue Zeile):

```
HALLO!
ICH BIN EIN ZX SPECTRUM
```

### Beispiel 2: Der Spectrum kann rechnen

```
10 PRINT 7
20 PRINT 3+4
30 PRINT 10-2
```

```
7
7
8
```

Siehst du? Bei `3+4` schreibt er nicht „3+4", sondern das Ergebnis: `7`.

### Beispiel 3: Mit oder ohne Anführungszeichen — großer Unterschied!

```
10 PRINT "5+5"
20 PRINT 5+5
```

```
5+5
10
```

Mit Anführungszeichen schreibt er stur ab. Ohne rechnet er!

### Beispiel 4: Der Klebe-Trick mit dem Semikolon

Ein Semikolon `;` klebt zwei Sachen in EINE Zeile zusammen:

```
10 PRINT "MEIN NAME IST ";"SPECCY"
```

```
MEIN NAME IST SPECCY
```

---

## Rätsel — was schreibt der Spectrum?

Schreib deine Antwort auf die Linien. Erst raten, dann am Spectrum testen!

### Rätsel 1

```
10 PRINT "GUTEN MORGEN"
```

_________________________________

### Rätsel 2

```
10 PRINT 6+3
```

_________________________________

### Rätsel 3

```
10 PRINT "6+3"
```

_________________________________

### Rätsel 4 — zwei Zeilen!

```
10 PRINT "ICH KANN RECHNEN:"
20 PRINT 100-1
```

_________________________________

_________________________________

### Rätsel 5

Der Stern `*` bedeutet „mal" (·). Also ist `2*10` das Gleiche wie 2·10.

```
10 PRINT 2*10
```

_________________________________

### Rätsel 6 — der Klebe-Trick

```
10 PRINT "ICH BIN ";8;" JAHRE ALT"
```

_________________________________

---

## Abtipp-Programm: Raketenstart!

Tipp das ganze Programm ab. Dann schreib `RUN` und drück ENTER!

```
 10 PRINT "ACHTUNG RAKETENSTART!"
 20 PRINT
 30 PRINT "    *"
 40 PRINT "   ***"
 50 PRINT "  *****"
 60 PRINT "   ***"
 70 PRINT "   ***"
 80 PRINT "  * * *"
 90 PRINT
100 PRINT 3
110 PRINT 2
120 PRINT 1
130 PRINT "START!"
```

Übrigens: `20 PRINT` ganz ohne etwas dahinter macht einfach eine leere Zeile —
wie eine Lücke zum Luftholen.

### Experimente

- Bau die Rakete größer! Mehr Sterne, mehr Zeilen.
- Lass den Countdown bei `5` starten statt bei `3`.
- Schreib deinen Namen auf die Rakete.
