param(
    [Parameter(Mandatory = $true)]
    [string]$BackupDir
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

$dumpPath = Join-Path $BackupDir "db.dump"
$uploadsPath = Join-Path $BackupDir "uploads.tar.gz"
$sumsPath = Join-Path $BackupDir "SHA256SUMS"

if (-not (Test-Path $dumpPath) -or -not (Test-Path $uploadsPath) -or -not (Test-Path $sumsPath)) {
    throw "El directorio '$BackupDir' no contiene db.dump, uploads.tar.gz y SHA256SUMS."
}

$pgUser = if ($env:POSTGRES_USER) { $env:POSTGRES_USER } else { "territorio" }
$pgDb = if ($env:POSTGRES_DB) { $env:POSTGRES_DB } else { "territorio" }

Write-Host "[1/5] Verificando integridad SHA-256..."
$expected = @{}
foreach ($line in Get-Content $sumsPath) {
    if ($line -match '^([a-fA-F0-9]{64})\s+(.+)$') {
        $expected[$matches[2].Trim()] = $matches[1].ToLower()
    }
}
foreach ($file in @("db.dump", "uploads.tar.gz")) {
    $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $BackupDir $file)).Hash.ToLower()
    if ($expected[$file] -ne $actual) {
        throw "Checksum inválido para $file"
    }
}

Write-Host "[2/5] Deteniendo servicio api durante la restauración..."
docker compose stop api
if ($LASTEXITCODE -ne 0) { throw "No se pudo detener api" }

Write-Host "[3/5] Restaurando PostgreSQL/PostGIS..."
cmd /c "docker compose exec -T db pg_restore -U $pgUser -d $pgDb --clean --if-exists --no-owner < `"$dumpPath`""
if ($LASTEXITCODE -ne 0) { throw "Fallo al restaurar db.dump" }

Write-Host "[4/5] Restaurando archivos privados (/data/uploads)..."
cmd /c "docker compose run --rm -T --no-deps --entrypoint sh api -c `"rm -rf /data/uploads/* && tar -xzf - -C /data/uploads`" < `"$uploadsPath`""
if ($LASTEXITCODE -ne 0) { throw "Fallo al restaurar uploads.tar.gz" }

Write-Host "[5/5] Reiniciando api y verificando disponibilidad..."
docker compose start api
if ($LASTEXITCODE -ne 0) { throw "No se pudo iniciar api" }

for ($i = 0; $i -lt 20; $i++) {
    docker compose exec -T api curl -fsS http://127.0.0.1:3000/api/v1/ready | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Host "Restauración completada y servicio listo."
        exit 0
    }
    Start-Sleep -Seconds 2
}

throw "api no respondió /ready tras restaurar."
