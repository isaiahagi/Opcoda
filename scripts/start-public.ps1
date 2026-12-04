# Starts Ollama, the model gateway, and the private tunnel that opcoda.cc chats through.
# Safe to run again: anything already running is reused. Ctrl+C stops only what this window started.
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

$tunnelConfig = "C:\Users\izzyi\Downloads\opcoda-coda-1.0-starter\tunnel\opcoda-model.yml"
if (-not (Test-Path $tunnelConfig)) { throw "Missing tunnel config: $tunnelConfig" }

function Test-Ollama {
  try {
    $null = Invoke-RestMethod http://127.0.0.1:11434/api/tags -TimeoutSec 3
    return $true
  } catch {
    return $false
  }
}

function Test-Gateway {
  try {
    $res = Invoke-WebRequest http://127.0.0.1:8000/health -UseBasicParsing -TimeoutSec 5
    return $res.StatusCode -eq 200
  } catch {
    return $false
  }
}

if (-not (Test-Ollama)) {
  Write-Host "starting Ollama..."
  Start-Process "C:\Users\izzyi\AppData\Local\Programs\Ollama\ollama app.exe"
  $deadline = (Get-Date).AddSeconds(45)
  while (-not (Test-Ollama)) {
    if ((Get-Date) -gt $deadline) { throw "Ollama did not start. Open the Ollama app, then run this again." }
    Start-Sleep -Seconds 1
  }
}
Write-Host "ollama   ready"

$ownGateway = $false
$listener = Get-NetTCPConnection -LocalPort 8000 -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
if ($listener -and (Test-Gateway)) {
  Write-Host "gateway  already running (pid $($listener.OwningProcess))"
} elseif ($listener) {
  Write-Host "gateway  port 8000 is stale (pid $($listener.OwningProcess)); restarting it"
  Stop-Process -Id $listener.OwningProcess -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  $ownGateway = $true
} else {
  $ownGateway = $true
}

$tunnel = $null
$ownTunnel = $false
$existingTunnel = Get-Process cloudflared -ErrorAction SilentlyContinue | Select-Object -First 1
if ($existingTunnel) {
  Write-Host "tunnel   already running (pid $($existingTunnel.Id))"
} else {
  $tunnel = Start-Process cloudflared -ArgumentList "tunnel", "--config", $tunnelConfig, "run" -PassThru -WindowStyle Hidden
  $ownTunnel = $true
  Write-Host "tunnel   $($tunnel.Id)"
}

Write-Host "opcoda.cc chat is up. Leave this window open."
try {
  if ($ownGateway) {
    node "$PSScriptRoot\model-gateway.mjs"
  } else {
    while ($true) { Start-Sleep -Seconds 3600 }
  }
} finally {
  if ($ownTunnel -and $tunnel -and -not $tunnel.HasExited) {
    Stop-Process -Id $tunnel.Id -Force
  }
}
