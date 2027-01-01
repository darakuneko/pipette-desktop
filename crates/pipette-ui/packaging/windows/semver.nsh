; The order of two versions by semantic versioning's precedence, for the
; installer page that tells an update from a reinstall and a downgrade.
;
;   !insertmacro CompareVersions "<a>" "<b>" $R0
;
; $R0 is 1 when a is the newer one, 0 when they are equal and -1 when a is
; the older one. Build metadata does not count. An empty b (an installation
; that names no version) is older than any a.

!macro CompareVersions A B RESULT
  Push "${B}"
  Push "${A}"
  Call CompareVersions
  Pop ${RESULT}
!macroend

Function CompareVersions
  ; $0: a, $1: b, $2: the result, $3 and $4: their pre-release parts
  Exch $0
  Exch
  Exch $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  Push $7
  Push $8
  Push $9

  StrCpy $2 1
  StrCmp $1 "" done

  ; Without the build metadata
  StrCpy $9 "+"
  StrCpy $8 $0
  Call SemverSplit
  StrCpy $0 $6
  StrCpy $8 $1
  Call SemverSplit
  StrCpy $1 $6

  ; The release in $0 and $1, the pre-release in $3 and $4
  StrCpy $9 "-"
  StrCpy $8 $0
  Call SemverSplit
  StrCpy $0 $6
  StrCpy $3 $8
  StrCpy $8 $1
  Call SemverSplit
  StrCpy $1 $6
  StrCpy $4 $8

  Push $3
  Push $4
  Call SemverCompareList
  Pop $4
  Pop $3
  StrCmp $2 0 0 done

  ; The same release: one without a pre-release part is the newer one.
  StrCmp $3 "" 0 a_is_pre
    StrCmp $4 "" done
    StrCpy $2 1
    Goto done
  a_is_pre:
  StrCmp $4 "" 0 both_pre
    StrCpy $2 -1
    Goto done
  both_pre:
  StrCpy $0 $3
  StrCpy $1 $4
  Call SemverCompareList

  done:
  StrCpy $0 $2
  Pop $9
  Pop $8
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; Takes the text in $8 apart at the first character $9: what is before it into
; $6, what follows it into $8 (empty without one). Changes $7.
Function SemverSplit
  StrCpy $6 ""
  next:
    StrCpy $7 $8 1
    StrCpy $8 $8 "" 1
    StrCmp $7 "" done
    StrCmp $7 $9 done
    StrCpy $6 "$6$7"
    Goto next
  done:
FunctionEnd

; Compares the dot-separated identifiers of $0 and $1 into $2: numbers by
; value and below words, words by their characters' codes, and of two lists
; that agree the shorter one is the lower. Changes $0, $1 and $3 to $9.
Function SemverCompareList
  next:
    StrCmp $0 "" 0 a_left
      StrCmp $1 "" same less
    a_left:
    StrCmp $1 "" more
    StrCpy $9 "."
    StrCpy $8 $0
    Call SemverSplit
    StrCpy $3 $6
    StrCpy $0 $8
    StrCpy $8 $1
    Call SemverSplit
    StrCpy $4 $6
    StrCpy $1 $8
    ; A number is what reads back as itself.
    IntOp $5 $3 + 0
    IntOp $6 $4 + 0
    StrCmpS $5 $3 a_number a_word
    a_number:
      StrCmpS $6 $4 numbers less
    a_word:
      StrCmpS $6 $4 more words
    numbers:
      IntCmp $3 $4 next less more
    words:
      System::Call 'kernel32::CompareStringOrdinal(w r3, i -1, w r4, i -1, i 0) i .r5'
      ; 1: less, 2: equal, 3: greater
      IntCmp $5 2 next less more
  same:
    StrCpy $2 0
    Return
  less:
    StrCpy $2 -1
    Return
  more:
    StrCpy $2 1
FunctionEnd
