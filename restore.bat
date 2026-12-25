@echo off
rem Brings the Windows taskbar back. Safe to run any time.
cd /d "%~dp0"
if exist nagisa.exe (start "" nagisa.exe --restore & exit /b)
if exist target\release\nagisa.exe (start "" target\release\nagisa.exe --restore & exit /b)
taskkill /f /im explorer.exe
start "" explorer.exe
