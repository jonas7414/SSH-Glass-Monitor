# Read-only. Run during steady polling with the desired SSH cards visible.
# CPU is expressed as a percentage of one logical processor and of the machine.
[CmdletBinding()]
param(
    [ValidateRange(5, 600)][int]$Seconds = 20,
    [int]$HudId = 0
)
$ErrorActionPreference = 'Stop'

function Get-GlassSnapshot {
    $processes = @(Get-CimInstance -ClassName Win32_Process -Filter "Name='oxide-hud.exe' OR Name='ssh.exe'" -Property Name,ProcessId,ParentProcessId,CreationDate,KernelModeTime,UserModeTime,WorkingSetSize)
    $owners = @{}
    foreach ($item in $processes) {
        if ($item.Name -eq 'oxide-hud.exe' -and (!$HudId -or $item.ProcessId -eq $HudId)) {
            $owners[$item.ProcessId] = $item.CreationDate
        }
    }
    if (!$owners.Count) { throw 'No matching oxide-hud.exe. Start SSH Glass first.' }
    $members = @($processes | Where-Object {
        $owners.ContainsKey($_.ProcessId) -or ($_.Name -eq 'ssh.exe' -and
            $owners.ContainsKey($_.ParentProcessId) -and
            $_.CreationDate -ge $owners[$_.ParentProcessId])
    })
    $filter = ($members | ForEach-Object { "IDProcess=$($_.ProcessId)" }) -join ' OR '
    $privateBytes = @{}
    foreach ($counter in Get-CimInstance -ClassName Win32_PerfRawData_PerfProc_Process -Filter $filter -Property IDProcess,WorkingSetPrivate) {
        $privateBytes[$counter.IDProcess] = $counter.WorkingSetPrivate
    }
    foreach ($item in $members) {
        if ($null -eq $privateBytes[$item.ProcessId]) { throw 'Missing private working set. Check Windows performance counters and try again.' }
        [pscustomobject]@{
            Key = "$($item.ProcessId)/$($item.CreationDate.Ticks)"
            Name = $item.Name
            CpuTicks = [long]$item.KernelModeTime + [long]$item.UserModeTime
            WorkingSet = $item.WorkingSetSize
            Private = $privateBytes[$item.ProcessId]
        }
    }
}

$timer = [Diagnostics.Stopwatch]::StartNew()
$first = @(Get-GlassSnapshot)
$keys = ($first.Key | Sort-Object) -join ','
$start = $timer.Elapsed.TotalSeconds
$samples = @($first)
do {
    Start-Sleep -Seconds 1
    $last = @(Get-GlassSnapshot)
    $elapsed = $timer.Elapsed.TotalSeconds - $start
    if ((($last.Key | Sort-Object) -join ',') -ne $keys) {
        throw 'Monitoring processes changed. Wait until all sessions are stable and repeat.'
    }
    $samples += $last
} while ($elapsed -lt $Seconds)

$cores = [Environment]::ProcessorCount
$rounds = $samples.Count / $first.Count
foreach ($name in 'oxide-hud.exe', 'ssh.exe', 'Total') {
    $rows = @($samples | Where-Object { $name -eq 'Total' -or $_.Name -eq $name })
    $before = ($first | Where-Object { $name -eq 'Total' -or $_.Name -eq $name } | Measure-Object CpuTicks -Sum).Sum
    $after = ($last | Where-Object { $name -eq 'Total' -or $_.Name -eq $name } | Measure-Object CpuTicks -Sum).Sum
    $cpu = 100.0 * ($after - $before) / [TimeSpan]::TicksPerSecond / $elapsed
    [pscustomobject]@{
        Name = $name
        Count = $rows.Count / $rounds
        CorePct = [math]::Round($cpu, 2)
        SystemPct = [math]::Round($cpu / $cores, 2)
        PrivateMiB = [math]::Round(($rows | Measure-Object Private -Sum).Sum / $rounds / 1MB, 2)
        WorkingSetMiB = [math]::Round(($rows | Measure-Object WorkingSet -Sum).Sum / $rounds / 1MB, 2)
    }
}
