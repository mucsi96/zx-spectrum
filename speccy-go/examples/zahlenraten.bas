10 REM Zahlenraten von 1 bis 100
20 LET n=INT (RND*100)+1
30 LET v=0
40 PRINT "Ich denke an eine Zahl"
50 PRINT "von 1 bis 100. Rate mal!"
60 INPUT "Dein Tipp? "; g
70 LET v=v+1
80 IF g>n THEN PRINT g;" ist zu gross!": GO TO 60
90 IF g<n THEN PRINT g;" ist zu klein!": GO TO 60
100 PRINT FLASH 1; "RICHTIG!"
110 PRINT "Du hast nur ";v;" Versuche gebraucht."
120 BEEP .2,0
130 BEEP .2,4
140 BEEP .4,7
150 INPUT "Noch ein Spiel (ja/nein)? "; a$
160 IF a$="ja" THEN CLS : GO TO 20
