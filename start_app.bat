@echo off
setlocal
cd /d "%~dp0"
set "PIP_CACHE_DIR=D:\Caches\pip-cache"
set "PYTHONPYCACHEPREFIX=D:\Caches\python\pycache"
set "TEMP=D:\Caches\tmp"
set "TMP=D:\Caches\tmp"
if "%~1"=="" (
    start "" "%~dp0.venv\Scripts\pythonw.exe" "%~dp0main.py"
) else (
    ".venv\Scripts\python.exe" main.py %*
    exit /b
)
