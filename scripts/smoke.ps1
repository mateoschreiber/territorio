param(
    [string]$BaseUrl = 'http://localhost:8080',
    [string]$AdminLogin = 'admin',
    [string]$AdminPassword = $env:SMOKE_ADMIN_PASSWORD
)

$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($AdminPassword)) {
    throw 'Define -AdminPassword o la variable de entorno SMOKE_ADMIN_PASSWORD antes de ejecutar.'
}

$base = "$($BaseUrl.TrimEnd('/'))/api/v1"

function Invoke-Api {
    param(
        [string]$Method,
        [string]$Path,
        [object]$Body = $null,
        [object]$Session = $null
    )
    $uri = if ($Path.StartsWith('http')) { $Path } else { "$base$Path" }
    $params = @{
        Method = $Method
        Uri = $uri
        Headers = @{ Origin = $BaseUrl.TrimEnd('/') }
        UseBasicParsing = $true
    }
    if ($Session) { $params.WebSession = $Session }
    if ($null -ne $Body) {
        $params.ContentType = 'application/json; charset=utf-8'
        $params.Body = ($Body | ConvertTo-Json -Depth 12 -Compress)
    }
    try {
        $resp = Invoke-WebRequest @params
        return @{ Status = [int]$resp.StatusCode; Body = ($resp.Content | ConvertFrom-Json) }
    } catch {
        $r = $_.Exception.Response
        if ($null -eq $r) { throw }
        $raw = $_.ErrorDetails.Message
        if ([string]::IsNullOrEmpty($raw)) {
            $sr = New-Object System.IO.StreamReader($r.GetResponseStream())
            $raw = $sr.ReadToEnd()
        }
        $parsed = $null
        try { $parsed = $raw | ConvertFrom-Json } catch { $parsed = $raw }
        return @{ Status = [int]$r.StatusCode; Body = $parsed }
    }
}

# 1. Health, Ready & sw.js
$h = Invoke-Api GET '/health'
if ($h.Status -ne 200 -or $h.Body.status -ne 'ok') { throw "Health failed: $($h.Status)" }
$r = Invoke-Api GET '/ready'
if ($r.Status -ne 200 -or $r.Body.status -ne 'ready') { throw "Ready failed: $($r.Status)" }
$sw = Invoke-WebRequest -Uri "$($BaseUrl.TrimEnd('/'))/sw.js" -UseBasicParsing
if ($sw.Content -notmatch "'/index\.html'") { throw 'sw.js missing /index.html' }
Write-Output "[OK] Health, Ready (PostGIS $($r.Body.postgis)) y sw.js"

# 2. CSRF Referer inválido
$req = [System.Net.HttpWebRequest]::Create("$base/auth/login")
$req.Method = 'POST'
$req.Referer = 'invalid-referer'
$req.ContentType = 'application/json'
$bytes = [System.Text.Encoding]::UTF8.GetBytes('{"login":"admin","password":"x"}')
$req.GetRequestStream().Write($bytes, 0, $bytes.Length)
try { $null = $req.GetResponse(); throw 'Expected 403 for malformed Referer' }
catch [System.Net.WebException] {
    $code = [int]$_.Exception.Response.StatusCode
    if ($code -ne 403) { throw "Expected 403 for malformed Referer, got $code" }
}
Write-Output '[OK] Guardia CSRF rechaza Referer inválido (403)'

# 3. Login Admin
$adminBody = @{ login = $AdminLogin; password = $AdminPassword } | ConvertTo-Json -Compress
$null = Invoke-WebRequest -Method POST -Uri "$base/auth/login" -Headers @{ Origin = $BaseUrl.TrimEnd('/') } -ContentType 'application/json; charset=utf-8' -Body $adminBody -SessionVariable adminSess -UseBasicParsing

# 4. Facilitador + Proyectos A y B
$suffix = [Guid]::NewGuid().ToString('N').Substring(0, 6)
$facLogin = "fac.$suffix"
$facCreate = Invoke-Api POST '/users' @{
    login = $facLogin
    display_name = "Facilitador $suffix"
    password = 'FacPassword!2026'
    role = 'facilitator'
    active = $true
} $adminSess
if ($facCreate.Status -ne 201) { throw "Create fac failed: $($facCreate.Status)" }
$facId = $facCreate.Body.id

$projA = Invoke-Api POST '/projects' @{ name = "Plaza A $suffix"; description = 'Smoke'; status = 'active'; config = @{ participation_mode = 'both'; allow_anonymous = $true } } $adminSess
$projB = Invoke-Api POST '/projects' @{ name = "Plaza B $suffix"; description = 'Smoke'; status = 'active' } $adminSess
$projAId = $projA.Body.id
$projBId = $projB.Body.id
$addMem = Invoke-Api POST "/projects/$projAId/members" @{ user_id = $facId } $adminSess
if ($addMem.Status -ne 201) { throw 'Add member failed' }

# 5. Plantilla Villa Cándida, publicación inmutable y v2 borrador
$formRes = Invoke-Api POST "/projects/$projAId/forms" @{ template = 'villa_candida' } $adminSess
$formId = $formRes.Body.form.id
$v1Id = $formRes.Body.versions[0].id
$qCount = ($formRes.Body.versions[0].schema_json.sections | ForEach-Object { $_.questions.Count } | Measure-Object -Sum).Sum
if ($qCount -ne 17) { throw "Expected 17 questions, got $qCount" }

$pubRes = Invoke-Api POST "/projects/$projAId/forms/$formId/versions/$v1Id/publish" @{} $adminSess
if ($pubRes.Status -ne 200) { throw 'Publish failed' }

$immutRes = Invoke-Api PATCH "/projects/$projAId/forms/$formId/versions/$v1Id" @{ title = 'Cambio ilegal' } $adminSess
if ($immutRes.Status -ne 409 -or $immutRes.Body.error.code -ne 'immutable_form_version') { throw 'Expected 409 immutable_form_version' }

$v2Res = Invoke-Api POST "/projects/$projAId/forms/$formId/versions" @{ source_version_id = $v1Id } $adminSess
if ($v2Res.Status -ne 201 -or $v2Res.Body.version_number -ne 2) { throw 'Expected v2 draft' }
Write-Output '[OK] Villa Cándida (17 ítems), v1 inmutable (409) y v2 borrador'

# 6. Facilitador: aislamiento B, claves desconocidas (422), borrador -> 409 -> 422 -> finalización
$facBody = @{ login = $facLogin; password = 'FacPassword!2026' } | ConvertTo-Json -Compress
$null = Invoke-WebRequest -Method POST -Uri "$base/auth/login" -Headers @{ Origin = $BaseUrl.TrimEnd('/') } -ContentType 'application/json; charset=utf-8' -Body $facBody -SessionVariable facSess -UseBasicParsing

if ((Invoke-Api GET "/projects/$projBId/forms" $null $facSess).Status -ne 403) { throw 'Expected 403 on Project B' }

$subId = [Guid]::NewGuid().ToString()
$badKey = Invoke-Api PUT "/projects/$projAId/submissions/$subId" @{
    form_version_id = $v1Id
    participation_mode = 'anonymous'
    started = $true
    answers = @{ zona_encuestado = 'del_barrio'; clave_basura = 'no_permitida' }
} $facSess
if ($badKey.Status -ne 422) { throw "Expected 422 for unknown answer key, got $($badKey.Status)" }

$put1 = Invoke-Api PUT "/projects/$projAId/submissions/$subId" @{
    form_version_id = $v1Id
    participation_mode = 'anonymous'
    started = $true
    answers = @{ zona_encuestado = 'del_barrio' }
} $facSess
if ($put1.Status -ne 200 -or $put1.Body.submission.revision -ne 1) { throw 'PUT 1 failed' }

$stale = Invoke-Api PUT "/projects/$projAId/submissions/$subId" @{
    form_version_id = $v1Id
    participation_mode = 'anonymous'
    started = $true
    answers = @{ zona_encuestado = 'del_barrio' }
    expected_revision = 99
} $facSess
if ($stale.Status -ne 409 -or $stale.Body.error.code -ne 'revision_conflict') { throw 'Expected 409 revision_conflict' }

if ((Invoke-Api POST "/projects/$projAId/submissions/$subId/finalize" @{ expected_revision = 1 } $facSess).Status -ne 422) {
    throw 'Expected 422 incomplete finalize'
}

$fullAnswers = @{
    zona_encuestado = 'del_barrio'
    conocimiento_construccion = $true
    conocimiento_jardineria = $false
    interes_autoconstruccion = $true
    frecuencia_visita = 'fines_de_semana'
    horario_visita = @('tardecita', 'noche')
    equipamiento_esencial = @('bancos', '__other__')
    equipamiento_esencial__other = 'Bebedero accesible'
    seguridad_sector = 4
    iluminacion_zona = 3
    valor_vegetacion = 5
    vegetacion_preferida = @('arboles_altos', 'aromaticas')
}
$put2 = Invoke-Api PUT "/projects/$projAId/submissions/$subId" @{
    form_version_id = $v1Id
    participation_mode = 'anonymous'
    started = $true
    answers = $fullAnswers
    expected_revision = 1
} $facSess
if ($put2.Status -ne 200 -or $put2.Body.submission.revision -ne 2) { throw 'PUT 2 failed' }

$finOk = Invoke-Api POST "/projects/$projAId/submissions/$subId/finalize" @{ expected_revision = 2 } $facSess
if ($finOk.Status -ne 200 -or $finOk.Body.submission.status -ne 'finalized') { throw 'Finalize failed' }
Write-Output '[OK] Validación estricta de claves (422), borrador, conflicto 409 y finalización'

# 7. Admin edit auditado + SAVEPOINT en baja de facilitador
if ((Invoke-Api PATCH "/projects/$projAId/submissions/$subId/admin-edit" @{ answers = $fullAnswers; reason = 'ok' } $adminSess).Status -ne 422) {
    throw 'Expected 422 reason_required'
}
$edited = $fullAnswers.Clone()
$edited.comentarios_adicionales = 'Aclarado en revisión'
$adminEdit = Invoke-Api PATCH "/projects/$projAId/submissions/$subId/admin-edit" @{
    answers = $edited
    reason = 'Corrección auditada desde smoke test'
    status = 'reviewed'
    expected_revision = 3
} $adminSess
if ($adminEdit.Status -ne 200 -or $adminEdit.Body.submission.status -ne 'reviewed') { throw 'Admin edit failed' }

$delFac = Invoke-Api DELETE "/users/$facId" $null $adminSess
if ($delFac.Status -ne 200 -or $delFac.Body.action -ne 'deactivated') { throw 'Expected SAVEPOINT deactivated' }
if ((Invoke-Api GET "/projects/$projAId/forms" $null $facSess).Status -ne 401) { throw 'Expected 401 after deactivation' }
Write-Output '[OK] Admin edit auditado y desactivación segura SAVEPOINT'

# 8. Fase 3: Categorías Villa Cándida, puntos GeoJSON/bbox, fotos privadas y modo solo mapa
$mtRes = Invoke-Api POST "/projects/$projAId/marker-types" @{ seed_default = $true } $adminSess
if ($mtRes.Status -ne 201 -or $mtRes.Body.marker_types.Count -ne 10) {
    throw "Expected 10 Villa Candida marker types, got $($mtRes.Body.marker_types.Count)"
}
$mtPlayground = ($mtRes.Body.marker_types | Where-Object { $_.slug -eq 'parque_infantil' }).id
$mtGym = ($mtRes.Body.marker_types | Where-Object { $_.slug -eq 'gym' }).id

$fac2Login = "fac2.$suffix"
$fac2Create = Invoke-Api POST '/users' @{
    login = $fac2Login; display_name = "Fac2 $suffix"; password = 'FacPassword!2026'; role = 'facilitator'; active = $true
} $adminSess
$null = Invoke-Api POST "/projects/$projAId/members" @{ user_id = $fac2Create.Body.id } $adminSess
$fac2Body = @{ login = $fac2Login; password = 'FacPassword!2026' } | ConvertTo-Json -Compress
$null = Invoke-WebRequest -Method POST -Uri "$base/auth/login" -Headers @{ Origin = $BaseUrl.TrimEnd('/') } -ContentType 'application/json; charset=utf-8' -Body $fac2Body -SessionVariable fac2Sess -UseBasicParsing

$featId = [Guid]::NewGuid().ToString()
$badManual = Invoke-Api PUT "/projects/$projAId/features/$featId" @{
    marker_type_id = $mtPlayground; lon = -57.5759; lat = -25.2637; capture_method = 'manual'; accuracy_m = 12; comment = 'Inválido'
} $fac2Sess
if ($badManual.Status -ne 422) { throw "Expected 422 manual with accuracy_m, got $($badManual.Status)" }

$featOk = Invoke-Api PUT "/projects/$projAId/features/$featId" @{
    marker_type_id = $mtPlayground; lon = -57.5759; lat = -25.2637; capture_method = 'manual'; comment = 'Juego infantil propuesto'
} $fac2Sess
if ($featOk.Status -ne 200 -or $featOk.Body.geometry.coordinates[0] -ne -57.5759) { throw 'Feature PUT failed' }
$mapSubId = $featOk.Body.properties.submission_id

$inBbox = Invoke-Api GET "/projects/$projAId/features?bbox=-57.60,-25.28,-57.55,-25.24" $null $fac2Sess
if ($inBbox.Status -ne 200 -or $inBbox.Body.features.Count -lt 1) { throw 'Expected feature inside bbox' }
$outBbox = Invoke-Api GET "/projects/$projAId/features?bbox=-58.0,-26.0,-57.9,-25.9" $null $fac2Sess
if ($outBbox.Status -ne 200 -or $outBbox.Body.features.Count -ne 0) { throw 'Expected 0 features outside bbox' }
if ((Invoke-Api GET "/projects/$projBId/features" $null $fac2Sess).Status -ne 403) { throw 'Expected 403 cross-project features' }

# Subida de foto PNG 1x1 válida vía multipart (PowerShell WebClient/HttpClient)
$pngBytes = [Convert]::FromBase64String('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==')
Add-Type -AssemblyName System.Net.Http
$handler = New-Object System.Net.Http.HttpClientHandler
$handler.CookieContainer = $fac2Sess.Cookies
$http = New-Object System.Net.Http.HttpClient($handler)
$http.DefaultRequestHeaders.Add('Origin', $BaseUrl.TrimEnd('/'))
$mp = New-Object System.Net.Http.MultipartFormDataContent
$fileContent = New-Object System.Net.Http.ByteArrayContent(,$pngBytes)
$fileContent.Headers.ContentType = [System.Net.Http.Headers.MediaTypeHeaderValue]::Parse('image/png')
$mp.Add($fileContent, 'file', 'punto.png')
$upResp = $http.PostAsync("$base/projects/$projAId/features/$featId/photos", $mp).Result
if ([int]$upResp.StatusCode -ne 201) { throw "Photo upload failed: $($upResp.StatusCode)" }
$uploadedFile = ($upResp.Content.ReadAsStringAsync().Result | ConvertFrom-Json)

$thumbResp = $http.GetAsync("$base/files/$($uploadedFile.id)?variant=thumb").Result
if ([int]$thumbResp.StatusCode -ne 200 -or $thumbResp.Content.Headers.ContentType.MediaType -ne 'image/jpeg') {
    throw 'Expected 200 image/jpeg for private thumbnail'
}
$http.Dispose()
$handler.Dispose()

$anonFile = Invoke-Api GET "/files/$($uploadedFile.id)"
if ($anonFile.Status -ne 401) { throw "Expected 401 for unauthenticated file access, got $($anonFile.Status)" }

$delMt = Invoke-Api DELETE "/projects/$projAId/marker-types/$mtPlayground" $null $adminSess
if ($delMt.Status -ne 200 -or $delMt.Body.action -ne 'deactivated') { throw 'Expected marker_type SAVEPOINT deactivated' }

$finMap = Invoke-Api POST "/projects/$projAId/submissions/$mapSubId/finalize" @{ expected_revision = 1 } $fac2Sess
if ($finMap.Status -ne 200 -or $finMap.Body.submission.status -ne 'finalized') { throw 'Map-only finalize failed' }
Write-Output '[OK] Fase 3: 10 categorías, bbox GiST, foto privada JPEG/miniatura y finalización solo mapa'
Write-Output 'SMOKE_ALL_PASSED'
