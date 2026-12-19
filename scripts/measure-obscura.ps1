param(
    [ValidateRange(1, 1440)]
    [int]$DurationMinutes = 15,

    [ValidateRange(1, 60)]
    [int]$IntervalSeconds = 2,

    [string]$OutputPath = ".\\obscura-metrics.csv"
)

$ErrorActionPreference = "Stop"
$processNames = @("obscura-browser", "obscura", "obscura-worker")
$logicalProcessors = [Math]::Max(1, [Environment]::ProcessorCount)
$previousCpu = @{}

function Get-ObscuraProcesses {
    $items = @()
    foreach ($name in $processNames) {
        $items += @(Get-Process -Name $name -ErrorAction SilentlyContinue)
    }
    return $items
}

$fullOutputPath = [System.IO.Path]::GetFullPath($OutputPath)
$outputDirectory = Split-Path -Parent $fullOutputPath
if ($outputDirectory -and -not (Test-Path -LiteralPath $outputDirectory)) {
    New-Item -ItemType Directory -Path $outputDirectory -Force | Out-Null
}

$rows = [System.Collections.Generic.List[object]]::new()
$stopAt = (Get-Date).AddMinutes($DurationMinutes)
Write-Host "Measuring Obscura processes for $DurationMinutes minute(s)."
Write-Host "Processes: $($processNames -join ', ')"
Write-Host "CSV: $fullOutputPath"
Write-Host "Launch Obscura Browser now if it is not already running."

while ((Get-Date) -lt $stopAt) {
    $sampleTime = Get-Date
    $processes = @(Get-ObscuraProcesses)
    $workingSet = [int64]0
    $privateBytes = [int64]0
    $cpuDeltaSeconds = 0.0
    $counted = 0
    $currentCpu = @{}

    foreach ($process in $processes) {
        try {
            $process.Refresh()
            $cpuSeconds = [double]$process.TotalProcessorTime.TotalSeconds
            $currentCpu[[int]$process.Id] = $cpuSeconds
            $workingSet += [int64]$process.WorkingSet64
            $privateBytes += [int64]$process.PrivateMemorySize64
            $counted++

            if ($previousCpu.ContainsKey([int]$process.Id)) {
                $delta = $cpuSeconds - [double]$previousCpu[[int]$process.Id]
                if ($delta -ge 0) {
                    $cpuDeltaSeconds += $delta
                }
            }
        }
        catch {
            Write-Verbose "Process $($process.Id) exited during sampling."
        }
    }

    $cpuPercent = [Math]::Round(
        100.0 * $cpuDeltaSeconds / $IntervalSeconds / $logicalProcessors,
        2
    )

    $row = [pscustomobject]@{
        Timestamp = $sampleTime.ToString("o")
        ProcessCount = $counted
        WorkingSetMB = [Math]::Round($workingSet / 1MB, 1)
        PrivateBytesMB = [Math]::Round($privateBytes / 1MB, 1)
        CpuPercentOfTotalCapacity = $cpuPercent
    }

    $rows.Add($row)
    Write-Host ("{0} | processes={1} | working={2} MB | private={3} MB | CPU={4}%" -f
        $sampleTime.ToString("HH:mm:ss"),
        $counted,
        $row.WorkingSetMB,
        $row.PrivateBytesMB,
        $cpuPercent
    )

    $previousCpu = $currentCpu
    Start-Sleep -Seconds $IntervalSeconds
}

$rows | Export-Csv -LiteralPath $fullOutputPath -NoTypeInformation -Encoding UTF8
Write-Host ""
Write-Host "Finished. Saved $($rows.Count) samples to:"
Write-Host $fullOutputPath
Write-Host "CPU is normalized to total logical-processor capacity; compare identical scenarios."
