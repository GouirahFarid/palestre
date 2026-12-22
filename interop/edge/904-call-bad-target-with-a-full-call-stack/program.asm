; 16 appels imbriques, puis un 17e CALL dont la cible (HALT) ne porte pas JUMPDEST.
    CALL l1
l1:
    JUMPDEST
    CALL l2
l2:
    JUMPDEST
    CALL l3
l3:
    JUMPDEST
    CALL l4
l4:
    JUMPDEST
    CALL l5
l5:
    JUMPDEST
    CALL l6
l6:
    JUMPDEST
    CALL l7
l7:
    JUMPDEST
    CALL l8
l8:
    JUMPDEST
    CALL l9
l9:
    JUMPDEST
    CALL l10
l10:
    JUMPDEST
    CALL l11
l11:
    JUMPDEST
    CALL l12
l12:
    JUMPDEST
    CALL l13
l13:
    JUMPDEST
    CALL l14
l14:
    JUMPDEST
    CALL l15
l15:
    JUMPDEST
    CALL l16
l16:
    JUMPDEST
    CALL bad
bad:
    HALT
