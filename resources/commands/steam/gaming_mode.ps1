# Закрывает окна пользовательских приложений. Оставляет Steam, Яндекс Музыку, оболочку Windows и Jarvis.
$ErrorActionPreference = 'SilentlyContinue'

$critical = @(
    'Idle', 'System', 'Registry', 'smss', 'csrss', 'wininit', 'services', 'LsaIso', 'lsass',
    'svchost', 'fontdrvhost', 'WUDFHost', 'dwm', 'explorer', 'ShellExperienceHost',
    'SearchHost', 'StartMenuExperienceHost', 'TextInputHost', 'sihost', 'taskhostw',
    'RuntimeBroker', 'dllhost', 'ctfmon', 'AggregatorHost', 'SecurityHealthSystray',
    'ApplicationFrameHost', 'SystemSettings', 'ShellHost', 'LockApp', 'UserOOBEBroker',
    'PhoneExperienceHost', 'GameInputSvc', 'gamingservices', 'gamingservicesnet'
)

function Test-KeepProcess {
    param($Proc)
    $name = $Proc.ProcessName
    $path = $null
    try { $path = $Proc.Path } catch {}

    if ($critical -contains $name) { return $true }

    if ($name -match 'jarvis' -or ($path -and $path -match '\\jarvis')) { return $true }
    if ($name -match 'Cursor' -or $name -match 'Code') { return $true }

    if ($path -and ($path -match '\\Steam\\' -or $path -match '\\steam\\')) { return $true }
    if ($name -match '^steam' -or $name -eq 'steamwebhelper' -or $name -eq 'steamservice') { return $true }

    if ($path) {
        if (($path -match 'Yandex' -and $path -match 'Music') -or ($path -match 'YandexMusic')) { return $true }
    }
    if ($name -match 'Yandex' -and $name -match 'Music') { return $true }

    return $false
}

Get-Process | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | ForEach-Object {
    if (-not (Test-KeepProcess $_)) {
        try {
            Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
        } catch {}
    }
}

exit 0
