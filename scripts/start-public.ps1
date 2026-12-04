# Starts the private tunnel and the local model gateway that opcoda.cc chats through.
# Leave this window open. Ctrl+C stops both.
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

$tunnelConfig = "C:\Users\izzyi\Downloads\opcoda-coda-1.0-starter\tunnel\opcoda-model.yml"
if (-not (Test-Path $tunnelConfig)) { throw "Missing tunnel config: $tunnelConfig" }

$tunnel = Start-Process cloudflared -ArgumentList "tunnel", "--config", $tunnelConfig, "run" -PassThru -WindowStyle Hidden
Write-Host "tunnel  $($tunnel.Id)"
try {
  node "$PSScriptRoot\model-gateway.mjs"
}
finally {
  if (-not $tunnel.HasExited) { Stop-Process -Id $tunnel.Id -Force }
}
