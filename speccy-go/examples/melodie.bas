10 REM Alle meine Entchen
20 PRINT "Alle meine Entchen..."
30 FOR i=1 TO 14
40 READ d
50 READ t
60 BEEP d,t
70 NEXT i
80 PRINT "Fertig!"
90 REM Dauer und Ton fuer jede Note
100 DATA .3,0, .3,2, .3,4, .3,5, .6,7, .6,7
110 DATA .3,9, .3,9, .3,9, .3,9, 1,7
120 DATA .3,9, .3,9, 1,7
