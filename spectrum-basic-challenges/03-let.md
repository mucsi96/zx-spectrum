# Challenge 3: LET — Kisten füllen!

Du kennst die Kisten schon von INPUT. Mit **LET** kannst du eine Kiste
**selbst füllen** — ohne dass jemand etwas eintippen muss:

```
LET A=5
```

heißt: „Nimm die Kiste `A` und leg eine 5 hinein."

Drei Regeln:

1. Auf dem Spectrum musst du **immer LET schreiben** — nur `A=5` mag er nicht!
2. Eine Kiste behält ihren Inhalt, bis du etwas Neues hineinlegst.
   Der alte Inhalt fliegt dann raus.
3. Für Wörter brauchst du wieder das `$`: `LET W$="HALLO"`.

> **Tasten-Tipp:** LET wohnt auf der Taste **L**.
> Das `=` bekommst du mit **SYMBOL SHIFT** + **L**.

---

## Beispiele — lies und staune

### Beispiel 1: Füllen und herausholen

```
10 LET A=5
20 PRINT A
30 PRINT A+A
```

```
5
10
```

Kein Anführungszeichen bei `PRINT A` — sonst würde er den BUCHSTABEN A
schreiben statt in die Kiste zu schauen!

### Beispiel 2: Der Zaubertrick — die Kiste zählt

```
10 LET P=3
20 PRINT P
30 LET P=P+1
40 PRINT P
```

```
3
4
```

Zeile 30 ist der Zaubertrick: „Nimm, was in `P` liegt, zähle 1 dazu
und leg es wieder in `P` zurück." Aus 3 wird 4!

### Beispiel 3: Wörter zusammenkleben

```
10 LET W$="HA"
20 PRINT W$+W$+W$
```

```
HAHAHA
```

Bei Wörtern bedeutet `+` nicht rechnen, sondern **aneinanderkleben**.

---

## Rätsel — was schreibt der Spectrum?

### Rätsel 1

```
10 LET X=10
20 PRINT X-4
```

_________________________________

### Rätsel 2 — zwei Kisten

```
10 LET A=2
20 LET B=3
30 PRINT A*B
```

_________________________________

### Rätsel 3

```
10 LET N$="BOB"
20 PRINT "HALLO ";N$
```

_________________________________

### Rätsel 4 — die Kiste zählt

```
10 LET C=0
20 LET C=C+5
30 LET C=C+5
40 PRINT C
```

_________________________________

### Rätsel 5 — Achtung, gemein!

```
10 LET A=1
20 LET A=7
30 PRINT A
```

_________________________________

(Denk dran: Wenn etwas Neues in die Kiste kommt, fliegt das Alte raus!)

---

## Abtipp-Programm: Der Gummibär-Laden

Du bist Verkäufer! Der Spectrum ist deine Kasse und rechnet alles aus.

```
 10 PRINT "DER GUMMIBAER-LADEN"
 20 LET P=2
 30 PRINT "EINE TUETE KOSTET ";P;" EURO"
 40 PRINT "WIE VIELE TUETEN?"
 50 INPUT T
 60 LET G=T*P
 70 PRINT "DAS MACHT ";G;" EURO"
 80 PRINT "DU BEZAHLST MIT 10 EURO"
 90 LET R=10-G
100 PRINT "RUECKGELD: ";R;" EURO"
```

So funktioniert es: In `P` liegt der Preis, in `T` deine Antwort,
in `G` das Ganze zusammengerechnet und in `R` das Rückgeld.

### Experimente

- Mach die Tüten teurer: Ändere Zeile 20 in `LET P=3`.
- Kauf mal 6 Tüten. Was passiert mit dem Rückgeld?
  (Der Spectrum kennt auch Minus-Geld — Schulden!)
- Bau ein zweites Produkt ein, zum Beispiel Schokolade für 4 Euro.
