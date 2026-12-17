@echo off
setlocal
for /f "usebackq tokens=*" %%I in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "DSSA_VSINSTALL=%%I"
if not defined DSSA_VSINSTALL exit /b 2
call "%DSSA_VSINSTALL%\VC\Auxiliary\Build\vcvars64.bat"
if errorlevel 1 exit /b 3
cl /nologo /W4 /std:c11 /D_CRT_SECURE_NO_WARNINGS engine\crates\restorekit-sys\vendor\usbmuxd\tests\restore_identity_fixtures.c /Fe:fixtures.exe
if errorlevel 1 exit /b 4
cl /nologo /W4 /std:c11 /D_CRT_SECURE_NO_WARNINGS tests\target_identity_oracle.c /Fe:oracle.exe
if errorlevel 1 exit /b 5
fixtures.exe
if errorlevel 1 exit /b 6
oracle.exe
exit /b %errorlevel%
