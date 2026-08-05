# Challenge 4: IF … THEN — Der Spectrum entscheidet!

Mit **IF … THEN** kann der Spectrum eine Frage prüfen und dann entscheiden:

```
IF A>5 THEN PRINT "GROSS"
```

heißt: **„WENN** in Kiste `A` mehr als 5 liegt, **DANN** schreib GROSS."
Wenn nicht, überspringt er den Befehl einfach und macht bei der
nächsten Zeile weiter.

Die Vergleichszeichen:

| Zeichen | Bedeutung |
|---|---|
| `=` | ist genau gleich |
| `>` | ist größer als |
| `<` | ist kleiner als |
| `<>` | ist NICHT gleich |

Merkhilfe für `<` und `>`: Das Zeichen ist ein Krokodilmaul — es will
immer die größere Zahl fressen!

> **Tasten-Tipp:** IF wohnt auf der Taste **U**, THEN bekommst du mit
> **SYMBOL SHIFT** + **G**. Die Krokodile: `<` ist SYMBOL SHIFT + **R**,
> `>` ist SYMBOL SHIFT + **T**.

---

## Beispiele — lies und staune

### Beispiel 1: Kind oder groß?

```
10 PRINT "WIE ALT BIST DU?"
20 INPUT A
30 IF A<10 THEN PRINT "DU BIST EIN KIND"
40 IF A>9 THEN PRINT "SCHON SO GROSS!"
```

Wenn du `8` eintippst:

```
WIE ALT BIST DU?
DU BIST EIN KIND
```

Zeile 30 trifft zu (8 ist kleiner als 10). Zeile 40 trifft nicht zu —
der Spectrum überspringt sie still.

### Beispiel 2: Das Geheimwort

IF … THEN funktioniert auch mit Wörtern:

```
10 PRINT "GEHEIMWORT?"
20 INPUT G$
30 IF G$="KEKS" THEN PRINT "TUER AUF!"
40 IF G$<>"KEKS" THEN PRINT "FALSCH!"
```

Wenn du `KEKS` eintippst: `TUER AUF!`
Wenn du irgendetwas anderes eintippst: `FALSCH!`

### Beispiel 3: IF und GO TO — die Schleife

Mit `GO TO` springt der Spectrum zu einer Zeilennummer zurück.
Zusammen mit IF kann er dadurch zählen:

```
10 LET C=1
20 PRINT C
30 LET C=C+1
40 IF C<6 THEN GO TO 20
50 PRINT "FERTIG"
```

```
1
2
3
4
5
FERTIG
```

Zeile 40 sagt: „Solange `C` kleiner als 6 ist, spring zurück zu Zeile 20!"
Erst bei 6 geht es weiter zu Zeile 50.

---

## Rätsel — was schreibt der Spectrum?

### Rätsel 1

```
10 LET A=7
20 IF A>5 THEN PRINT "GROSS"
30 IF A<5 THEN PRINT "KLEIN"
```

_________________________________

### Rätsel 2

```
10 INPUT Z
20 IF Z=10 THEN PRINT "TREFFER"
30 IF Z<>10 THEN PRINT "DANEBEN"
```

Eingetippt wird: `9`

_________________________________

### Rätsel 3 — die Schleife

```
10 LET C=0
20 LET C=C+2
30 PRINT C
40 IF C<6 THEN GO TO 20
```

_________________________________

_________________________________

_________________________________

### Rätsel 4 — mit Wörtern

```
10 LET T$="KATZE"
20 IF T$="HUND" THEN PRINT "WUFF"
30 IF T$="KATZE" THEN PRINT "MIAU"
```

_________________________________

### Rätsel 5 — Achtung, gemein!

```
10 LET A=5
20 IF A>5 THEN PRINT "ZU GROSS"
30 IF A<5 THEN PRINT "ZU KLEIN"
40 PRINT "ENDE"
```

_________________________________

(Ist 5 größer als 5? Ist 5 kleiner als 5? Hmmm …)

---

## Abtipp-Programm: Das Drachen-Abenteuer

Ein Spiel, in dem DU entscheidest, wie die Geschichte weitergeht!
Tipp bei jeder Frage `1` oder `2` ein.

```
 10 PRINT "DAS DRACHEN-ABENTEUER"
 20 PRINT "DU STEHST VOR EINER HOEHLE"
 30 PRINT "1 = REINGEHEN"
 40 PRINT "2 = WEGLAUFEN"
 50 INPUT W
 60 IF W=2 THEN GO TO 200
 70 PRINT "IN DER HOEHLE SITZT"
 80 PRINT "EIN KLEINER DRACHE"
 90 PRINT "1 = STREICHELN"
100 PRINT "2 = LAUT BRUELLEN"
110 INPUT W
120 IF W=1 THEN GO TO 300
130 PRINT "DER DRACHE ERSCHRICKT UND"
140 PRINT "PUSTET RAUCH. HUSTE HUSTE!"
150 PRINT "ENDE"
160 STOP
200 PRINT "DU RENNST NACH HAUSE"
210 PRINT "ZUM ABENDESSEN. ENDE"
220 STOP
300 PRINT "DER DRACHE SCHNURRT!"
310 PRINT "IHR SEID JETZT FREUNDE"
320 PRINT "ENDE"
```

`STOP` bedeutet: „Hier ist das Programm zu Ende" — sonst würde der
Spectrum einfach in das nächste Ende weiterrutschen!
(STOP bekommst du mit SYMBOL SHIFT + **A**.)

### Experimente

- Spiel alle drei Enden durch. Findest du sie?
- Erfinde ein viertes Ende: Bei `2 = LAUT BRUELLEN` könnte der Drache
  ja auch zurückbrüllen … (Neue Zeilen ab 400 und ein neues IF!)
- Bau eine dritte Frage ein: Was machst du mit deinem neuen
  Drachen-Freund?
