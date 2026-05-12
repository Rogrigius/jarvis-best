# Завершает процессы, чей путь к exe лежит внутри каталога установки (steamapps/common/...).
# 1) Win32_Process.ExecutablePath — не у всех процессов заполнен.
# 2) Get-Process.Path — обычно есть у игр пользователя (основной способ для Dota 2 / CS2 и т.д.).
param(
    [Parameter(Mandatory = $true)]
    [string]$GameRoot
)

$ErrorActionPreference = 'SilentlyContinue'

if (-not (Test-Path -LiteralPath $GameRoot)) {
    [Console]::Error.WriteLine("close_game: GameRoot not found: $GameRoot")
    exit 1
}

$GameRoot = (Resolve-Path -LiteralPath $GameRoot).Path
if (-not $GameRoot.EndsWith('\')) { $GameRoot = $GameRoot + '\' }

$ids = @{}

# --- WMI
try {
    Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
        Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($GameRoot, [StringComparison]::OrdinalIgnoreCase) } |
        ForEach-Object { $ids[$_.ProcessId] = $true }
} catch {}

# --- Get-Process (Path) — основной путь для многих Steam-игр
try {
    Get-Process -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            $path = $_.Path
            if ($path -and $path.StartsWith($GameRoot, [StringComparison]::OrdinalIgnoreCase)) {
                $ids[$_.Id] = $true
            }
        } catch {}
    }
} catch {}

if ($ids.Count -eq 0) {
    [Console]::Error.WriteLine("close_game: no processes under: $GameRoot")
    exit 2
}

foreach ($procId in $ids.Keys) {
    try {
        Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue
    } catch {}
}

exit 0
