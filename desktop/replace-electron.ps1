# Instala o app em Electron, abre, e põe este por cima. Só para o CI: mexe no que
# está instalado na máquina.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'this changes what is installed on the machine' }

$data = "$env:APPDATA\Watchpile"
gh release download v0.3.0 --repo Digit4w/watchpile-server --pattern '*.exe' --dir electron
Start-Process (Get-Item electron\*.exe) -ArgumentList '/S' -Wait
$old = (Get-ItemProperty 'HKCU:\Software\bae0ff8e-caab-5f95-bcad-c88f205d4aaa').InstallLocation
if (-not (Test-Path "$old\Watchpile.exe")) { throw "the Electron app is not in $old" }
Start-Process "$old\Watchpile.exe"
for ($i = 0; $i -lt 60 -and -not (Test-Path "$data\watchpile.db"); $i++) { Start-Sleep 1 }
Start-Sleep 5

# Com ele aberto, que é como a atualização acontece.
Start-Process (Get-Item desktop\target\package\*.exe) -ArgumentList '/S' -Wait
if (Test-Path $old) { throw "the Electron app is still in $old" }
if (-not (Test-Path "$data\watchpile.db")) { throw 'the library is gone' }
$entries = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' |
  Where-Object DisplayName -like 'Watchpile*'
if (@($entries).Count -ne 1) { throw "installed $(@($entries).Count) times" }

$new = ($entries.InstallLocation).Trim('"')
node desktop\smoke.mjs "$new\watchpile.exe"
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Start-Process "$new\uninstall.exe" -ArgumentList '/S', "_?=$new" -Wait
if (Test-Path "$new\watchpile.exe") { throw 'it did not uninstall' }
if (-not (Test-Path "$data\watchpile.db")) { throw 'uninstalling took the library' }
