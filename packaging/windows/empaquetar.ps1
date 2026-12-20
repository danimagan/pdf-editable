# Empaqueta la app ya compilada para Windows: el instalador (Inno Setup) y el .zip portable, en dist\.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\empaquetar.ps1 [-Bin target\release] [-Inno ISCC.exe]
#
# Necesita los dos ejecutables (cargo build --release), los recursos de win-x64 (herramientas/recursos.sh win-x64), las
# licencias (herramientas/licencias.py) e Inno Setup 6. Junto al ejecutable va el archivo «instalacion», que dice de qué
# paquete es: solo la del instalador se actualiza sola.
param([string]$Bin = 'target\release', [string]$Inno = '')
$ErrorActionPreference = 'Stop'

# ProviderPath: la ruta sin el prefijo de PowerShell, también desde \\wsl.localhost\…
$Raiz = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).ProviderPath
$Bin = (Resolve-Path (Join-Path $Raiz $Bin)).ProviderPath
$Dist = Join-Path $Raiz 'dist'
$Obra = Join-Path $Dist 'obra-windows'
$App = Join-Path $Obra 'PDF Editable'
$Version = (Select-String -Path (Join-Path $Raiz 'Cargo.toml') -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

$Archivos = "$Bin\pdf-editable-app.exe", "$Bin\pdf-editable.exe", "$Raiz\recursos\win-x64\pdfium.dll", "$Raiz\LICENSE",
            "$Raiz\recursos\LICENCIAS-DE-TERCEROS.txt"
# Los modelos que leen lo escaneado, en su carpeta, junto a pdfium.dll
$Modelos = 'detectar.onnx', 'leer.onnx', 'leer.yml' | ForEach-Object { "$Raiz\recursos\win-x64\ocr\$_" }
foreach ($f in $Archivos + $Modelos) { if (-not (Test-Path $f)) { throw "Falta $f" } }
# Lo dibuja crates\app\build.rs al compilar
$Icono = Get-ChildItem "$Bin\build" -Recurse -Filter 'pdf-editable.ico' | Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $Icono) { throw 'Falta pdf-editable.ico: compila antes la app para Windows' }
$Iscc = if ($Inno) { $Inno } else {
        "${env:ProgramFiles(x86)}", $env:ProgramFiles, "$env:LOCALAPPDATA\Programs" |
        ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1 }
if (-not $Iscc -or -not (Test-Path $Iscc)) { throw 'Falta Inno Setup 6 (ISCC.exe)' }

if (Test-Path $Obra) { Remove-Item -Recurse -Force $Obra }
New-Item -ItemType Directory -Force $App | Out-Null
Get-ChildItem $Dist -Filter 'pdf-editable-*-windows-x64-*' | Remove-Item -Force
Copy-Item $Archivos $App
New-Item -ItemType Directory "$App\ocr" | Out-Null
Copy-Item $Modelos "$App\ocr"

Set-Content -NoNewline -Encoding ascii "$App\instalacion" 'portable'
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($App, "$Dist\pdf-editable-$Version-windows-x64-portable.zip",
                                                     [System.IO.Compression.CompressionLevel]::Optimal, $true)

Set-Content -NoNewline -Encoding ascii "$App\instalacion" 'instalador'
& $Iscc /Qp "/DVersion=$Version" "/DOrigen=$App" "/DSalida=$Dist" "/DIcono=$($Icono.FullName)" "$PSScriptRoot\instalador.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup ha fallado: código $LASTEXITCODE" }
Remove-Item -Recurse -Force $Obra

Get-ChildItem $Dist -Filter "pdf-editable-$Version-windows-x64-*" | Format-Table Name, Length -AutoSize
