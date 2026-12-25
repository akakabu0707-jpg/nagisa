@echo off
setlocal
cd /d "%~dp0"
title なぎさ アップデート
echo.
echo  [1/3] 新しいコードを確認しています
if exist .git (
  git pull --ff-only
  if errorlevel 1 goto nopull
) else (
  echo        GitHubとつないでいないので、このフォルダーの中身で作ります
)
echo.
echo  [2/3] 作っています（なぎさは動いたままで大丈夫です）
cargo build --release --locked --target-dir build
if errorlevel 1 goto nobuild
echo.
echo  [3/3] 入れ替えています
set "TO=%LOCALAPPDATA%\Programs\Nagisa"
if not exist "%TO%" mkdir "%TO%"
start "" /wait "build\release\nagisa.exe" --quit
if exist "%TO%\nagisa.exe" copy /y "%TO%\nagisa.exe" "%TO%\nagisa-old.exe" >nul
copy /y "build\release\nagisa.exe" "%TO%\nagisa.exe" >nul
if errorlevel 1 goto nocopy
copy /y restore.bat "%TO%\restore.bat" >nul
start "" "%TO%\nagisa.exe" --updated
echo.
echo  できました。画面に「使う」が出たら押してください。
timeout /t 6 >nul
exit /b 0

:nopull
echo.
echo  新しいコードを取ってこられませんでした。何も変えていません。
pause
exit /b 1
:nobuild
echo.
echo  うまく作れませんでした。今のなぎさは、そのまま使えます。
echo  この画面の内容をClaudeに送ってください。
pause
exit /b 1
:nocopy
echo.
echo  入れ替えられませんでした。前のなぎさを開き直します。
if exist "%TO%\nagisa.exe" start "" "%TO%\nagisa.exe"
pause
exit /b 1
