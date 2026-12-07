param(
    [string]$BaseUrl = "http://localhost:8080"
)

$ErrorActionPreference = "Stop"

$adminLogin = $env:SMOKE_ADMIN_LOGIN
$adminPassword = $env:SMOKE_ADMIN_PASSWORD
if ([string]::IsNullOrWhiteSpace($adminLogin) -or [string]::IsNullOrWhiteSpace($adminPassword)) {
    Write-Host "Define SMOKE_ADMIN_LOGIN y SMOKE_ADMIN_PASSWORD en el entorno para ejecutar smoke.ps1."
    exit 0
}

function Invoke-Api {
    param(
        [string]$Method,
        [string]$Path,
        [object]$Body = $null,
        [Microsoft.PowerShell.Commands.WebRequestSession]$Session = $null,
        [hashtable]$Headers = @{},
        [int[]]$ExpectedStatus = @(200)
    )
    $uri = "$BaseUrl$Path"
    $params = @{
        Method = $Method
        Uri = $uri
        Headers = $Headers
        UseBasicParsing = $true
    }
    if ($Session) { $params.WebSession = $Session }
    if ($null -ne $Body) {
        $params.ContentType = "application/json"
        $params.Body = ($Body | ConvertTo-Json -Depth 10 -Compress)
    }

    try {
        $resp = Invoke-WebRequest @params
        $status = [int]$resp.StatusCode
        $content = $resp.Content
    } catch [System.Net.WebException] {
        $httpResp = $_.Exception.Response
        if (-not $httpResp) { throw }
        $status = [int]$httpResp.StatusCode
        $reader = New-Object System.IO.StreamReader($httpResp.GetResponseStream())
        $content = $reader.ReadToEnd()
    }

    if ($ExpectedStatus -notcontains $status) {
        throw "Error en $Method $Path: esperado $($ExpectedStatus -join ',') y devolvio $status -> $content"
    }

    $json = $null
    if ($content -and ($content.TrimStart().StartsWith("{") -or $content.TrimStart().StartsWith("["))) {
        $json = $content | ConvertFrom-Json
    }
    return [pscustomobject]@{ Status = $status; Content = $content; Json = $json }
}

Write-Host "[1/6] Health, readiness y CSRF..."
Invoke-Api -Method "GET" -Path "/api/v1/health" | Out-Null
Invoke-Api -Method "GET" -Path "/api/v1/ready" | Out-Null
Invoke-Api -Method "POST" -Path "/api/v1/auth/login" -Body @{ login = $adminLogin; password = $adminPassword } -Headers @{ Origin = "https://evil.example" } -ExpectedStatus @(403) | Out-Null

Write-Host "[2/6] Login admin y proyecto temporal..."
$adminSession = New-Object Microsoft.PowerShell.Commands.WebRequestSession
Invoke-Api -Method "POST" -Path "/api/v1/auth/login" -Body @{ login = $adminLogin; password = $adminPassword } -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null

$projRes = Invoke-Api -Method "POST" -Path "/api/v1/projects" -Body @{
    name = "Smoke Temporal $([guid]::NewGuid().ToString().Substring(0,8))"
    description = "Proyecto efimero de verificacion"
    status = "active"
    config = @{
        participation_mode = "both"
        allow_anonymous = $false
        map = @{ center = @(-55.8569, -27.3334); zoom = 14 }
    }
} -Headers @{ Origin = $BaseUrl } -Session $adminSession -ExpectedStatus @(201)
$pid = $projRes.Json.id

try {
    Write-Host "[3/6] Categorias, formulario y relevamiento..."
    $catRes = Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/marker-types" -Body @{
        label = "Prueba"
        color = "#1F5C45"
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession -ExpectedStatus @(201)
    $mtId = $catRes.Json.marker_types[0].id

    $formRes = Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/forms" -Body @{
        title = "Encuesta Smoke"
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession -ExpectedStatus @(201)
    $formId = $formRes.Json.form.id
    $verId = $formRes.Json.versions[0].id

    Invoke-Api -Method "PATCH" -Path "/api/v1/projects/$pid/forms/$formId/versions/$verId" -Body @{
        schema_json = @{
            sections = @(
                @{
                    id = "sec_1"
                    title = "General"
                    questions = @(
                        @{ id = "puntaje"; label = "Puntaje"; question_type = "number"; required = $true },
                        @{ id = "foto_1"; label = "Foto"; question_type = "file"; required = $false }
                    )
                }
            )
        }
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null
    Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/forms/$formId/versions/$verId/publish" -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null

    Write-Host "[4/6] Validando preservacion de datos voluntarios y question_id..."
    $subId = [guid]::NewGuid().ToString()
    Invoke-Api -Method "PUT" -Path "/api/v1/projects/$pid/submissions/$subId" -Body @{
        form_version_id = $verId
        participation_mode = "voluntary"
        started = $true
        answers = @{ puntaje = -5 }
        voluntary_data = @{ nombre_o_alias = "Vecino Smoke" }
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null

    $up2 = Invoke-Api -Method "PUT" -Path "/api/v1/projects/$pid/submissions/$subId" -Body @{
        form_version_id = $verId
        participation_mode = "voluntary"
        started = $true
        answers = @{ puntaje = -5 }
        expected_revision = 1
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession
    if ($up2.Json.voluntary_data.nombre_o_alias -ne "Vecino Smoke") {
        throw "Los datos voluntarios se perdieron al omitir voluntary_data."
    }

    Write-Host "[5/6] Validando flujo solo-mapa y admin-edit..."
    $featId = [guid]::NewGuid().ToString()
    $featRes = Invoke-Api -Method "PUT" -Path "/api/v1/projects/$pid/features/$featId" -Body @{
        marker_type_id = $mtId
        lon = -55.8569
        lat = -27.3334
        capture_method = "manual"
        comment = "Punto solo mapa"
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession
    $mapSubId = $featRes.Json.properties.submission_id

    Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/submissions/$mapSubId/finalize" -Body @{ expected_revision = 1 } -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null
    Invoke-Api -Method "PATCH" -Path "/api/v1/projects/$pid/submissions/$mapSubId/admin-edit" -Body @{
        answers = @{}
        reason = "Revision administrativa solo mapa"
        status = "reviewed"
    } -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null

    Write-Host "[6/6] Validando exportaciones..."
    Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/submissions/$subId/finalize" -Body @{ expected_revision = 2 } -Headers @{ Origin = $BaseUrl } -Session $adminSession | Out-Null
    $csv = Invoke-Api -Method "GET" -Path "/api/v1/projects/$pid/exports/csv?dataset=submissions" -Session $adminSession
    if ($csv.Content -match "'-5") {
        throw "El numero negativo -5 fue exportado con apostrofo."
    }
    Invoke-Api -Method "GET" -Path "/api/v1/projects/$pid/exports/geojson" -Session $adminSession | Out-Null
    Invoke-Api -Method "GET" -Path "/api/v1/projects/$pid/exports/xlsx" -Session $adminSession | Out-Null
    Invoke-Api -Method "GET" -Path "/api/v1/projects/$pid/exports/gpkg" -Session $adminSession | Out-Null

    Write-Host "SMOKE_ALL_PASSED"
} finally {
    Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/submissions/purge" -Body @{ confirm = $true } -Headers @{ Origin = $BaseUrl } -Session $adminSession -ExpectedStatus @(200, 404) | Out-Null
    Invoke-Api -Method "POST" -Path "/api/v1/projects/$pid/archive" -Headers @{ Origin = $BaseUrl } -Session $adminSession -ExpectedStatus @(200, 404) | Out-Null
}
