# Sedno

Jak były ułożone bufory na prototypie, od góry:
* `I_RST` (U6)
* `O_STRB -> /STBA` (U5)
* `PA` (HC595 U1, pin 1 u góry)  
* `IBFA -> O_ACK` (U4)
* `PB` (HC165 U2, pin 1 u góry) i za nim:
  * `/OBFB - I_STRB` - na P 14 U2
  * `I_DO` z pinu 9


Gniazdo DB na lewej keawędzi - płytka 63mm w pionie, 56 w poziomie
