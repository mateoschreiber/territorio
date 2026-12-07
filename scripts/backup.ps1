param(
    [string]$BackupRoot = ".\backups"
)

$ErrorActionPreference = "Stop"

if (Test-Path ".env") {
    foreach ($line in Get-Content ".env") {
        if ($line -match '^\s*([^#=]+?)\s*=\s*(.*)\s*$') {
            $k = $matches[1].Trim()
            $v = $matches[2].Trim().Trim('"').Trim("'")
            if (-not [Environment]::GetEnvironmentVariable($k)) {
                [Environment]::SetEnvironmentVariable($k, $v, "Process")
            }
        }
    }
}

$stamp = (Get-Date).ToUniversalTime().ToString("yyyyMMdd-HHmmss")
$targetDir = Join-Path $BackupRoot "territorio-$stamp"
New-Item -ItemType Directory -Force -Path $targetDir | Out-Null

$pgUser = if ($env:POSTGRES_USER) { $env:POSTGRES_USER } else { "territorio" }
$pgDb = if ($env:POSTGRES_DB) { $env:POSTGRES_DB } else { "territorio" }

Write-Host "[1/3] Exportando base de datos PostgreSQL/PostGIS..."
$dumpPath = Join-Path $targetDir "db.dump"
cmd /c "docker compose exec -T db pg_dump -U $pgUser -d $pgDb --format=custom --no-owner > `"$dumpPath`""
if ($LASTEXITCODE -ne 0) { throw "Fallo al exportar db.dump" }

Write-Host "[2/3] Empaquetando archivos privados (/data/uploads)..."
$uploadsPath = Join-Path $targetDir "uploads.tar.gz"
cmd /c "docker compose exec -T api tar -czf - -C /data/uploads . > `"$uploadsPath`""
if ($LASTEXITCODE -ne 0) { throw "Fallo al exportar uploads.tar.gz" }

Write-Host "[3/3] Calculando sumas SHA-256..."
$h1 = (Get-FileHash -Algorithm SHA256 $dumpPath).Hash.ToLower()
$h2 = (Get-FileHash -Algorithm SHA256 $uploadsPath).Hash.ToLower()
@("$h1  db.dump", "$h2  uploads.tar.gz") | Set-Content -Encoding Ascii (Join-Path $targetDir "SHA256SUMS")

Write-Host "Backup completado en: $targetDir"
