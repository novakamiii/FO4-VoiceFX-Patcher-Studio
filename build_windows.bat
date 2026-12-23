@echo off
setlocal
cd /d "%~dp0"

where py >nul 2>nul
if errorlevel 1 (
    echo Python Launcher was not found.
    echo This script is for developers building the EXE. End users should download the prebuilt EXE.
    pause
    exit /b 1
)

py -3 -m pip install --upgrade pip
if errorlevel 1 goto :failed
py -3 -m pip install -r requirements-build.txt
if errorlevel 1 goto :failed
py -3 -m unittest -v test_core.py
if errorlevel 1 goto :failed
py -3 -m PyInstaller --noconfirm --clean --onefile --windowed --name VoiceFX_Patcher_Studio --version-file windows_version_info.txt voicefx_patcher_studio.py
if errorlevel 1 goto :failed

echo.
echo Build complete: dist\VoiceFX_Patcher_Studio.exe
pause
exit /b 0

:failed
echo.
echo Build failed. Review the error output above.
pause
exit /b 1
