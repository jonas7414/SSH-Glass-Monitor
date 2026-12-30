#requires -Version 5.1
[CmdletBinding()]
param()
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$file = Join-Path $PSScriptRoot 'hud.json'
$config = Get-Content -Raw -Encoding UTF8 -LiteralPath $file | ConvertFrom-Json
$title = (Read-Host 'Unique SSH profile / window title (exact spelling)').Trim()
if ([string]::IsNullOrWhiteSpace($title)) { throw 'Missing title' }
$address = (Read-Host 'Host or IP exactly as in OxideTerm').Trim()
$userNameText = (Read-Host 'SSH username').Trim()
foreach ($part in @($address,$userNameText)) {
    if ($part -notmatch '^(?!-)[a-zA-Z0-9_.:-]+$') { throw 'Unsupported host or username' }
}
$portText = Read-Host 'SSH port [22]'
$port = if ($portText) { [int]$portText } else { 22 }
if ($port -lt 1 -or $port -gt 65535) { throw 'Invalid port' }
$key = (Read-Host 'Optional key file path (Enter for SSH agent or default keys, never type a password)').Trim('" ')
if ($key) { $key = (Get-Item -LiteralPath $key -ErrorAction Stop).FullName }
$mount = Read-Host 'Linux mount point [/]'
if (!$mount) { $mount = '/' }
if (!$mount.StartsWith('/')) { throw 'Use an absolute mount point' }
$alpha = Read-Host "Opacity 10-100 [$($config.opacity)]"
if ($alpha) {
    if ([int]$alpha -lt 10 -or [int]$alpha -gt 100) { throw 'Invalid opacity' }
    $config.opacity = [int]$alpha
}
$profile = [pscustomobject]@{host=$address;username=$userNameText;port=$port;identityFile=$key;mount=$mount}
$config.hosts | Add-Member -MemberType NoteProperty -Name $title -Value $profile -Force
[IO.File]::WriteAllText($file,($config | ConvertTo-Json -Depth 6),[Text.UTF8Encoding]::new($false))
Write-Host "Saved $file. Monitoring uses a separate OpenSSH connection."
