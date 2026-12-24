# Z dist/Lumen Player udělá jediný soubor dist/setup/Lumen-Player-Setup.exe. Potřebuje Visual C++ (Build Tools).
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$version = (cargo metadata --no-deps --format-version 1 --manifest-path "$root/Cargo.toml" | ConvertFrom-Json).packages.Where({ $_.name -eq "lumen" }).version
$numbers = ($version -replace "\.", ",") + ",0"
New-Item "$root/dist/setup" -ItemType Directory -Force | Out-Null
& "$env:SystemRoot/System32/tar.exe" -a -cf "$root/dist/payload.zip" -C "$root/dist/Lumen Player" .
if ($LASTEXITCODE -ne 0) { throw "balíček se nevytvořil" }
$studio = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products * -property installationPath
$build = @"
@echo off
call "$studio\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
cd /d "$PSScriptRoot" || exit /b 1
rc /nologo /d LUMEN_NUMBERS=$numbers /fo ..\dist\setup.res setup.rc || exit /b 1
cl /nologo /std:c++17 /EHsc /O2 /MT /utf-8 /W3 /DUNICODE /D_UNICODE /D_CRT_SECURE_NO_WARNINGS "/DLUMEN_VERSION=L\"$version\"" setup.cpp /Fo..\dist\setup.obj /Fe..\dist\setup\Lumen-Player-Setup.exe /link /SUBSYSTEM:WINDOWS ..\dist\setup.res user32.lib gdi32.lib ole32.lib shell32.lib shlwapi.lib advapi32.lib comctl32.lib gdiplus.lib dwmapi.lib || exit /b 1
"@
Set-Content "$root/dist/setup.cmd" $build
cmd /c "`"$root/dist/setup.cmd`""
if ($LASTEXITCODE -ne 0) { throw "instalátor se nesestavil" }
