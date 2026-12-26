@echo off
setlocal
rem Instalador de Behemoth para Windows (paquete portable / ZIP).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
set "RC=%ERRORLEVEL%"
if not "%RC%"=="0" echo [FAIL] La instalacion termino con errores (codigo %RC%).
exit /b %RC%
