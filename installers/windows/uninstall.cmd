@echo off
setlocal
rem Desinstalador de Behemoth para Windows (paquete portable / ZIP).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0uninstall.ps1" %*
set "RC=%ERRORLEVEL%"
if not "%RC%"=="0" echo [FAIL] La desinstalacion termino con errores (codigo %RC%).
exit /b %RC%
