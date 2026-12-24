# Prueba lo empaquetado en dist\: instala en silencio, convierte, se actualiza como lo hace la app, rechaza una versión
# anterior, desinstala sin dejar nada y prueba la portable.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\probar.ps1 [-Todo]
#
# La configuración va a una carpeta de prueba. Con -Todo, en GitHub Actions, prueba también el menú contextual y el
# PATH, que son del usuario: en un equipo de verdad no se tocan.
param([switch]$Todo)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$Raiz = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).ProviderPath
$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) "pdf-editable-pruebas-$PID"
$Dir = Join-Path $Tmp 'la app'
$env:APPDATA = Join-Path $Tmp 'appdata'    # La heredan la app y el instalador
$Config = Join-Path $env:APPDATA 'PDF Editable'
New-Item -ItemType Directory -Force $Config | Out-Null
Copy-Item "$Raiz\dist\pdf-editable-*-windows-x64-*" $Tmp
$Instalador = (Get-Item "$Tmp\pdf-editable-*-instalador.exe").FullName
$Zip = (Get-Item "$Tmp\pdf-editable-*-portable.zip").FullName
$Exe = Join-Path $Dir 'pdf-editable-app.exe'
$Acceso = Join-Path ([Environment]::GetFolderPath('Programs')) 'PDF Editable.lnk'
$Aislado = "$env:LOCALAPPDATA\Packages\dmgtools.pdf-editable.aislado"
$Id = (Select-String -Path "$PSScriptRoot\instalador.iss" -Pattern '^#define Id "(.+)"').Matches[0].Groups[1].Value
$Clave = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{$Id}_is1"
$Menu = 'HKCU:\Software\Classes\SystemFileAssociations\.pdf\shell\pdf-editable\command'
$MenuCarpetas = 'HKCU:\Software\Classes\Directory\Background\shell\pdf-editable\shell'
$Callado = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
if (Test-Path $Clave) { throw 'PDF Editable ya está instalado: desinstálalo antes de esta prueba' }

function Comprobar($bien, $que) {
    if (-not $bien) { throw "❌ $que" }
    Write-Host "✅ $que"
}

# Espera hasta un minuto a que algo se cumpla
function Esperar($que) {
    foreach ($i in 1..120) {
        if (& $que) { return $true }
        Start-Sleep -Milliseconds 500
    }
    $false
}

function Instalar([string[]]$mas = @()) { (Start-Process $Instalador -ArgumentList ($Callado + "/DIR=`"$Dir`"" + $mas) -Wait -PassThru).ExitCode }

function Desinstalar([string[]]$mas = @()) {
    Start-Process "$Dir\unins000.exe" -ArgumentList ($Callado + $mas) -Wait
    Comprobar (Esperar { -not (Test-Path $Dir) }) 'Desinstalada: no queda su carpeta'
    Comprobar (-not (Test-Path $Clave) -and -not (Test-Path $Acceso)) 'Ni en la lista de aplicaciones ni en el menú Inicio'
    Comprobar (-not (Test-Path $Aislado)) 'Ni la identidad del proceso aislado'
}

function Convertir($exe, $nombre) {
    $d = New-Item -ItemType Directory -Force (Join-Path $Tmp $nombre)
    $pdf = Get-ChildItem "$Raiz\tests\corpus\*.pdf" | Where-Object { $_.Name -notmatch 'escanead|protegid|31-paginas' } | Select-Object -First 1
    Copy-Item $pdf.FullName "$d\prueba.pdf"
    & $exe "$d\prueba.pdf" | Out-Null
    Comprobar ($LASTEXITCODE -eq 0 -and (Test-Path "$d\prueba-editable.pdf")) "Convierte ($nombre)"
}

# Cierra la app como la X: un aviso a su ventana con título
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Ventanas {
    delegate bool Cada(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(Cada f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextLength(IntPtr h);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static bool Cerrar(int id) {
        bool hecho = false;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == id && IsWindowVisible(h) && GetWindowTextLength(h) > 0) { PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); hecho = true; }
            return true;
        }, IntPtr.Zero);
        return hecho;
    }
}
"@
function Cerrar($p, $que) {
    $cerrada = (Esperar { [Ventanas]::Cerrar($p.Id) }) -and $p.WaitForExit(30000)
    if (-not $cerrada) { $p | Stop-Process -Force }
    Comprobar $cerrada "Se abre y se cierra: $que"
}
function Abiertas { @(Get-Process pdf-editable-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe }) }

try {
    $entorno = { (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames') }
    $path = & $entorno
    $opciones = "menu_contextual = $("$Todo".ToLower())`nactualizaciones = false`ntema = 2`n"
    [System.IO.File]::WriteAllText("$Config\config.toml", $opciones)

    Comprobar ((Instalar @(if ($Todo) { "/TASKS=terminal" })) -eq 0) 'Se instala en silencio'
    Comprobar ((Get-Content "$Dir\instalacion") -eq 'instalador' -and (Test-Path $Acceso)) 'Con su marca y en el menú Inicio'
    $datos = (Get-Item $Exe).VersionInfo
    Comprobar ($datos.CompanyName -eq 'dmgtools' -and $datos.FileVersion -eq (Get-ItemProperty $Clave).DisplayVersion) 'El ejecutable lleva su versión'
    Convertir "$Dir\pdf-editable.exe" 'instalada'
    if ($Todo) {
        Comprobar ((& $entorno).Split(';') -contains $Dir) 'En el PATH, porque se ha pedido'
    } else {
        Comprobar ((& $entorno) -eq $path) 'El PATH no cambia si no se pide'
    }

    # Como al actualizar desde la app: el instalador espera a que se cierre todo, instala encima y la vuelve a abrir
    $app = Start-Process $Exe -PassThru
    $editor = Start-Process $Exe -ArgumentList '--editar' -PassThru
    Start-Sleep -Seconds 4
    if ($Todo) { Comprobar ((Get-ItemProperty $Menu).'(default)' -eq "`"$Exe`" `"%1`"") 'Menú contextual puesto' }
    if ($Todo) { Comprobar ((Get-ItemProperty "$MenuCarpetas\2-con\command").'(default)' -eq "`"$Exe`" --subcarpetas `"%V\.`"") 'También en el fondo de las carpetas, con o sin subcarpetas' }
    (Get-Item "$Dir\LICENSE").LastWriteTime = '2000-01-01'
    Remove-Item "$Dir\LICENCIAS-DE-TERCEROS.txt"
    $nuevo = Start-Process $Instalador -ArgumentList ($Callado + '/SP-' + '/REABRIR=1' + "/LOG=`"$Tmp\actualizacion.log`"") -PassThru
    Cerrar $app 'la ventana principal'
    Start-Sleep -Seconds 3
    Comprobar (-not $nuevo.HasExited -and -not (Test-Path "$Dir\LICENCIAS-DE-TERCEROS.txt")) 'El instalador espera también al editor suelto'
    Cerrar $editor 'el editor suelto'
    Comprobar ($nuevo.WaitForExit(120000) -and (Test-Path "$Dir\LICENCIAS-DE-TERCEROS.txt")) 'Se actualiza en la misma carpeta'
    Comprobar (Esperar { Abiertas }) 'Y se vuelve a abrir'
    Cerrar (Abiertas)[0] 'la app ya actualizada'
    Comprobar ([System.IO.File]::ReadAllText("$Config\config.toml") -eq $opciones) 'La configuración se conserva'

    # Si la actualización no se puede hacer, queda la que había, abierta
    $version = (Get-ItemProperty $Clave).DisplayVersion
    Set-ItemProperty $Clave DisplayVersion '99.0.0'
    $codigo = Instalar
    Set-ItemProperty $Clave DisplayVersion $version
    Comprobar ($codigo -ne 0) 'Una versión anterior no se instala en silencio encima de otra más nueva'

    Desinstalar
    Comprobar ((Get-ChildItem $Config).Name -eq 'config.toml') 'De la configuración solo queda config.toml'
    Comprobar ((& $entorno) -eq $path) 'El PATH, como estaba'
    if ($Todo) { Comprobar (-not (Test-Path $Menu) -and -not (Test-Path $MenuCarpetas)) 'Sin menú contextual' }

    Comprobar ((Instalar) -eq 0) 'Se vuelve a instalar'
    Desinstalar '/BORRARCONFIGURACION=1'
    Comprobar (-not (Test-Path $Config)) 'Si se pide, tampoco queda la configuración'

    Expand-Archive $Zip -DestinationPath "$Tmp\portable"
    $suya = "$Tmp\portable\PDF Editable"
    Comprobar ((Get-Content "$suya\instalacion") -eq 'portable') 'La portable lleva su marca'
    Convertir "$suya\pdf-editable.exe" 'portable'
    Cerrar (Start-Process "$suya\pdf-editable-app.exe" -PassThru) 'la portable'
    Start-Process "$suya\pdf-editable-app.exe" -ArgumentList '--desinstalar', '--con-configuracion' -Wait
    Comprobar (-not (Test-Path $Config) -and -not (Test-Path $Aislado)) 'La portable también quita lo que deja'
    Write-Host "`nTodo correcto"
} finally {
    Abiertas | Stop-Process -Force
    if (Test-Path "$Dir\unins000.exe") { Start-Process "$Dir\unins000.exe" -ArgumentList $Callado -Wait }
    Start-Sleep -Seconds 2
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}
