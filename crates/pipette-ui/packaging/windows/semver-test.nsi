; Runs CompareVersions (semver.nsh) over its cases, for
; scripts/test-windows-installer.ps1: compile with -DOUTFILE=<exe> and run
; with /S. The exit code is 1 when a case fails; semver-test.log beside the
; program names the failures. scripts/package-windows checks the expected
; values against the version order of the release scripts.

Unicode true
RequestExecutionLevel user
SilentInstall silent
Name "semver-test"
OutFile "${OUTFILE}"

!include LogicLib.nsh
!include "semver.nsh"

Var Failed

!macro EXPECT A B WANTED
  !insertmacro CompareVersions "${A}" "${B}" $R0
  ${If} $R0 != "${WANTED}"
    FileWrite $R9 '"${A}" against "${B}": $R0, not ${WANTED}$\r$\n'
    StrCpy $Failed 1
  ${EndIf}
!macroend

Section
  StrCpy $Failed 0
  FileOpen $R9 "$EXEDIR\semver-test.log" w

  !insertmacro EXPECT "0.8.0" "0.7.0" 1
  !insertmacro EXPECT "0.7.0" "0.8.0" -1
  !insertmacro EXPECT "0.8.0" "0.8.0" 0
  !insertmacro EXPECT "0.8.1" "0.8.0" 1
  !insertmacro EXPECT "0.10.0" "0.9.0" 1
  !insertmacro EXPECT "1.0.0" "0.99.99" 1
  !insertmacro EXPECT "0.8.0-beta.2" "0.8.0" -1
  !insertmacro EXPECT "0.8.0" "0.8.0-beta.2" 1
  !insertmacro EXPECT "0.8.0-beta.2" "0.7.0" 1
  !insertmacro EXPECT "0.7.0" "0.8.0-beta.2" -1
  !insertmacro EXPECT "0.8.0-beta.2" "0.8.0-beta.2" 0
  !insertmacro EXPECT "0.8.0-beta.10" "0.8.0-beta.2" 1
  !insertmacro EXPECT "0.8.0-alpha.1" "0.8.0-beta.1" -1
  !insertmacro EXPECT "0.8.0-rc.1" "0.8.0-beta.4" 1
  !insertmacro EXPECT "0.8.0-beta" "0.8.0-beta.1" -1
  !insertmacro EXPECT "0.8.0-beta.1" "0.8.0-beta.beta" -1
  !insertmacro EXPECT "0.8.0-beta.beta" "0.8.0-beta.1" 1
  !insertmacro EXPECT "0.8.0-Beta" "0.8.0-alpha" -1
  !insertmacro EXPECT "0.8.0+build.2" "0.8.0+build.1" 0
  ; An installation that names no version
  !insertmacro EXPECT "0.8.0" "" 1

  FileClose $R9
  ${If} $Failed = 1
    SetErrorLevel 1
  ${EndIf}
SectionEnd
