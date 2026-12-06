<#
.SYNOPSIS
  Measures startup time and idle memory of a launcher (whole process tree).

.DESCRIPTION
  Starts the executable, waits for its main window, lets it settle and then sums, over every process it
  started (children, grandchildren...), the private working set (the "Memory" column of Task Manager),
  the private bytes (commit) and the working set. Only the processes this script started are closed.

  Use -AttachPid to measure an already running launcher without starting or closing anything.

.EXAMPLE
  ./scripts/bench-launchers.ps1 -Exe C:\RustTarget\release\TakumiLauncher.exe -Label Takumi -Runs 3
  ./scripts/bench-launchers.ps1 -Exe "$env:APPDATA\.minecraft\TLauncher.exe" -Label TLauncher -IdleSeconds 30
  ./scripts/bench-launchers.ps1 -AttachPid 19516 -Label "Takumi (open)"
#>
param(
  [string]$Exe,
  [string]$Label = 'launcher',
  [int]$Runs = 1,
  [int]$IdleSeconds = 20,
  [int]$TimeoutSeconds = 90,
  [int]$AttachPid = 0,
  [hashtable]$Env = @{},
  # Also measure after minimizing the main window (what a launcher costs while you play).
  [switch]$Minimize,
  [switch]$KeepOpen
)

$ErrorActionPreference = 'Stop'
Add-Type -Namespace Bench -Name User32 -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr hWnd, int nCmdShow);'

function Get-MainWindow([System.Collections.Generic.HashSet[int]]$Ids) {
  foreach ($id in $Ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p -and $p.MainWindowHandle -ne 0) { return $p.MainWindowHandle }
  }
  return [IntPtr]::Zero
}

function Get-RowSum($Rows, [string]$Label, $Run, $WindowSec) {
  [pscustomobject]@{
    Label = $Label; Run = $Run; WindowSec = $WindowSec
    PrivateWS = ($Rows | Measure-Object PrivateWS -Sum).Sum
    Commit = ($Rows | Measure-Object Commit -Sum).Sum
    WS = ($Rows | Measure-Object WS -Sum).Sum
    Procs = $Rows.Count
  }
}

function Get-Tree([int]$RootId, [Nullable[datetime]]$Since) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CreationDate
  $ids = [System.Collections.Generic.HashSet[int]]::new()
  [void]$ids.Add($RootId)
  do {
    $added = $false
    foreach ($p in $all) {
      # CreationDate guards against reused process ids of unrelated older processes.
      if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId) -and
          (-not $Since -or $p.CreationDate -ge $Since)) {
        [void]$ids.Add([int]$p.ProcessId); $added = $true
      }
    }
  } while ($added)
  return $ids
}

function Measure-Tree([System.Collections.Generic.HashSet[int]]$Ids) {
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
    Where-Object { $Ids.Contains([int]$_.IDProcess) -and $_.IDProcess -ne 0 }
  $rows = foreach ($p in $perf) {
    [pscustomobject]@{
      Pid       = [int]$p.IDProcess
      Name      = $p.Name
      PrivateWS = [math]::Round($p.WorkingSetPrivate / 1MB, 1)
      Commit    = [math]::Round($p.PrivateBytes / 1MB, 1)
      WS        = [math]::Round($p.WorkingSet / 1MB, 1)
    }
  }
  return @($rows)
}

function Wait-Window([System.Diagnostics.Process]$Proc, [datetime]$Since) {
  $watch = [System.Diagnostics.Stopwatch]::StartNew()
  while ($watch.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
    foreach ($id in (Get-Tree $Proc.Id $Since)) {
      $p = Get-Process -Id $id -ErrorAction SilentlyContinue
      if ($p -and $p.MainWindowHandle -ne 0) { return $watch.Elapsed.TotalSeconds }
    }
    Start-Sleep -Milliseconds 50
  }
  return $null
}

$results = @()
if ($AttachPid) {
  $rows = Measure-Tree (Get-Tree $AttachPid $null)
  $rows | Sort-Object PrivateWS -Descending | Format-Table -AutoSize | Out-String | Write-Host
  $results += [pscustomobject]@{
    Label = $Label; Run = 0; WindowSec = $null
    PrivateWS = ($rows | Measure-Object PrivateWS -Sum).Sum
    Commit = ($rows | Measure-Object Commit -Sum).Sum
    WS = ($rows | Measure-Object WS -Sum).Sum; Procs = $rows.Count
  }
} else {
  if (-not (Test-Path $Exe)) { throw "No existe: $Exe" }
  for ($run = 1; $run -le $Runs; $run++) {
    $saved = @{}
    foreach ($k in $Env.Keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $Env[$k]) }
    $since = (Get-Date).AddSeconds(-1)
    $proc = Start-Process -FilePath $Exe -WorkingDirectory (Split-Path $Exe) -PassThru
    foreach ($k in $Env.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }

    $windowSec = Wait-Window $proc $since
    Start-Sleep -Seconds $IdleSeconds
    $ids = Get-Tree $proc.Id $since
    $rows = Measure-Tree $ids
    if ($run -eq $Runs) { $rows | Sort-Object PrivateWS -Descending | Format-Table -AutoSize | Out-String | Write-Host }
    $results += Get-RowSum $rows $Label $run $(if ($windowSec) { [math]::Round($windowSec, 2) } else { $null })
    if ($Minimize) {
      $hwnd = Get-MainWindow $ids
      if ($hwnd -ne [IntPtr]::Zero) {
        [void][Bench.User32]::ShowWindow($hwnd, 6) # SW_MINIMIZE
        Start-Sleep -Seconds 10
        $ids = Get-Tree $proc.Id $since
        $rows = Measure-Tree $ids
        if ($run -eq $Runs) { $rows | Sort-Object PrivateWS -Descending | Format-Table -AutoSize | Out-String | Write-Host }
        $results += Get-RowSum $rows "$Label (minimizado)" $run $null
      }
    }
    if (-not $KeepOpen) {
      foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
      Start-Sleep -Seconds 3
    }
  }
}

$results | Format-Table -AutoSize | Out-String | Write-Host
$median = { param($xs) $s = @($xs | Sort-Object); $s[[math]::Floor($s.Count / 2)] }
foreach ($group in ($results | Group-Object Label)) {
  $g = $group.Group
  Write-Host ("MEDIANA {0}: ventana {1} s, memoria privada {2} MB, commit {3} MB, procesos {4}" -f $group.Name,
    (& $median $g.WindowSec), (& $median $g.PrivateWS), (& $median $g.Commit), (& $median $g.Procs))
}
