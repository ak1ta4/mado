<#
.SYNOPSIS
    Instala o actualiza Mado como aplicación normal de Windows (por usuario, sin UAC).
.DESCRIPTION
    Copia mado.exe + assets a %LOCALAPPDATA%\Programs\Mado, genera el icono .ico,
    crea acceso directo en el Menú Inicio y Autoarranque, y registra la app en
    Configuración -> Aplicaciones instaladas (con desinstalador incluido).
#>
param(
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$RepoDir    = Split-Path -Parent $MyInvocation.MyCommand.Path
$SrcExe     = Join-Path $RepoDir "target\release\mado.exe"
$SrcAssets  = Join-Path $RepoDir "assets"
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Mado"
$DstExe     = Join-Path $InstallDir "mado.exe"
$DstIcon    = Join-Path $InstallDir "mado.ico"
$StartLnk   = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Mado.lnk"
$StartupLnk = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\Mado.lnk"
$RegPath    = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Mado"

if ($Uninstall) {
    Get-Process -Name "mado" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
    Remove-Item $StartLnk, $StartupLnk -Force -ErrorAction SilentlyContinue
    Remove-Item $RegPath -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path $InstallDir) { Remove-Item $InstallDir -Recurse -Force }
    Write-Host "Mado desinstalado correctamente."
    exit 0
}

if (-not (Test-Path $SrcExe)) {
    throw "No se encuentra $SrcExe. Compila primero con: cargo build --release"
}

# Cerrar instancia activa si está abierta desde InstallDir
Get-Process -Name "mado" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
Copy-Item $SrcExe $DstExe -Force
if (Test-Path $SrcAssets) {
    Copy-Item $SrcAssets (Join-Path $InstallDir "assets") -Recurse -Force
}

# Copiar este script como desinstalador dentro de InstallDir
Copy-Item $MyInvocation.MyCommand.Path (Join-Path $InstallDir "instalar-mado.ps1") -Force

# Generar mado.ico desde assets\mado-logo.png si existe
$LogoPng = Join-Path $SrcAssets "mado-logo.png"
if (Test-Path $LogoPng) {
    try {
        Add-Type -AssemblyName System.Drawing
        $bmp = [System.Drawing.Bitmap]::FromFile($LogoPng)
        $resized = New-Object System.Drawing.Bitmap($bmp, 256, 256)
        $msPng = New-Object System.IO.MemoryStream
        $resized.Save($msPng, [System.Drawing.Imaging.ImageFormat]::Png)
        $pngBytes = $msPng.ToArray()
        $fs = [System.IO.File]::Create($DstIcon)
        $bw = New-Object System.IO.BinaryWriter($fs)
        $bw.Write([UInt16]0)        # reserved
        $bw.Write([UInt16]1)        # icon type
        $bw.Write([UInt16]1)        # count
        $bw.Write([Byte]0)          # width (256)
        $bw.Write([Byte]0)          # height (256)
        $bw.Write([Byte]0)          # color count
        $bw.Write([Byte]0)          # reserved
        $bw.Write([UInt16]1)        # planes
        $bw.Write([UInt16]32)       # bpp
        $bw.Write([UInt32]$pngBytes.Length)
        $bw.Write([UInt32]22)       # offset
        $bw.Write($pngBytes)
        $bw.Close(); $fs.Close(); $msPng.Dispose(); $resized.Dispose(); $bmp.Dispose()
    } catch {
        Write-Host "Aviso: no se pudo generar mado.ico ($($_.Exception.Message)); se usará el icono del exe."
    }
}

$IconLoc = if (Test-Path $DstIcon) { "$DstIcon,0" } else { "$DstExe,0" }

# Accesos directos (Menú Inicio + Autoarranque)
$ws = New-Object -ComObject WScript.Shell
foreach ($lnkPath in @($StartLnk, $StartupLnk)) {
    $sc = $ws.CreateShortcut($lnkPath)
    $sc.TargetPath = $DstExe
    $sc.WorkingDirectory = $InstallDir
    $sc.IconLocation = $IconLoc
    $sc.Description = "Mado — Shell nativo para Windows 11"
    $sc.Save()
}

# Registrar en Aplicaciones instaladas de Windows (HKCU, sin UAC)
$sizeKB = [int][math]::Ceiling(((Get-ChildItem $InstallDir -Recurse -File | Measure-Object Length -Sum).Sum) / 1KB)
New-Item -Path $RegPath -Force | Out-Null
Set-ItemProperty -Path $RegPath -Name "DisplayName"      -Value "Mado"
Set-ItemProperty -Path $RegPath -Name "DisplayVersion"   -Value "1.0.0"
Set-ItemProperty -Path $RegPath -Name "Publisher"        -Value "akit4"
Set-ItemProperty -Path $RegPath -Name "InstallLocation"  -Value $InstallDir
Set-ItemProperty -Path $RegPath -Name "DisplayIcon"      -Value $IconLoc
Set-ItemProperty -Path $RegPath -Name "UninstallString"  -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\instalar-mado.ps1`" -Uninstall"
Set-ItemProperty -Path $RegPath -Name "EstimatedSize"    -Value $sizeKB -Type DWord
Set-ItemProperty -Path $RegPath -Name "NoModify"         -Value 1 -Type DWord
Set-ItemProperty -Path $RegPath -Name "NoRepair"         -Value 1 -Type DWord

Write-Host "Mado instalado en: $InstallDir"
Write-Host "Menú Inicio:       $StartLnk"
Write-Host "Autoarranque:      $StartupLnk"
Write-Host "Registrado en Configuración -> Aplicaciones instaladas."
