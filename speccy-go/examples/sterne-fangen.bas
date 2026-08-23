10 REM Sterne fangen! Steuern mit o und p
20 CLS
30 LET punkte=0
40 LET korb=15
50 FOR runde=1 TO 10
60 LET sx=INT (RND*30)+1
70 FOR sy=0 TO 19
80 CLS
90 PRINT AT 0,0; "Punkte: "; punkte
100 PRINT AT sy,sx; INK 6; BRIGHT 1; "*"
110 PRINT AT 21,korb; INK 2; "U"
120 LET t$=INKEY$
130 IF t$="o" AND korb>0 THEN LET korb=korb-1
140 IF t$="p" AND korb<31 THEN LET korb=korb+1
150 PAUSE 5
160 NEXT sy
170 IF sx=korb THEN LET punkte=punkte+1: BEEP .1,12
180 IF sx<>korb THEN BEEP .1,-12
190 NEXT runde
200 CLS
210 PRINT AT 10,8; "Du hast "; punkte; " Sterne!"
220 IF punkte>=5 THEN PRINT AT 12,8; FLASH 1; "SUPER GEMACHT!"
