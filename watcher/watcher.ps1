param([string]$DataDir = (Join-Path $env:LOCALAPPDATA 'PortTracker'), [string]$MutexName = 'Local\PortTracker-Watcher')

$ErrorActionPreference = 'Continue'
$Utf8 = New-Object Text.UTF8Encoding $false
$SettingsFile = Join-Path $DataDir 'settings.json'
$ReposFile = Join-Path $DataDir 'repos.json'
$StateFile = Join-Path $DataDir 'state.json'
$LogFile = Join-Path $DataDir 'watch.log'
$StatusFile = Join-Path $DataDir 'status.json'
$PassesFile = Join-Path $DataDir 'passes.json'
$RequestsFile = Join-Path $DataDir 'requests.jsonl'
$ResultsFile = Join-Path $DataDir 'results.json'
$CheckNowFlag = Join-Path $DataDir 'check-now.flag'

New-Item -ItemType Directory -Force $DataDir | Out-Null
$env:GIT_TERMINAL_PROMPT = '0'
$env:GCM_INTERACTIVE = 'never'
foreach ($v in 'GIT_ASKPASS', 'SSH_ASKPASS') { Remove-Item "Env:$v" -ErrorAction SilentlyContinue }

function Write-Log([string]$Text) {
    $line = '{0}  {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Text
    Write-Host $line
    try { [IO.File]::AppendAllText($LogFile, $line + "`r`n", $Utf8) } catch { }
}

function Write-Json([string]$Path, $Value) {
    $tmp = "$Path.tmp"
    [IO.File]::WriteAllText($tmp, (ConvertTo-Json -InputObject $Value -Depth 6 -Compress), $Utf8)
    Move-Item $tmp $Path -Force
}

function Read-Json([string]$Path) {
    foreach ($p in @($Path, "$Path.bak")) {
        if (-not (Test-Path $p)) { continue }
        try {
            $raw = [IO.File]::ReadAllText($p).TrimStart([char]0xFEFF)
            if ($raw.Trim()) { return ($raw | ConvertFrom-Json) }
        } catch { }
    }
    return $null
}

function Short([string]$s) { if ($s -and $s.Length -ge 7) { return $s.Substring(0, 7) } return "$s" }

function Get-Settings {
    $s = Read-Json $SettingsFile
    if (-not $s) { $s = [pscustomobject]@{} }
    return $s
}

function Get-Setting($s, [string]$Name, $Default) {
    if ($s.PSObject.Properties[$Name] -and $null -ne $s.$Name -and "$($s.$Name)" -ne '') { return $s.$Name }
    return $Default
}

$script:Status = [ordered]@{ pid = $PID; started = (Get-Date).ToString('o'); phase = 'starting'; detail = ''; done = 0; total = 0
    pass_started = $null; pass_ended = $null; next_pass = $null; last_news = @(); auth = 'none'; updated = $null }

function Set-Status([string]$Phase, [string]$Detail = '', [int]$Done = -1, [int]$Total = -1) {
    try {
        $script:Status.phase = $Phase
        $script:Status.detail = $Detail
        if ($Done -ge 0) { $script:Status.done = $Done }
        if ($Total -ge 0) { $script:Status.total = $Total }
        $script:Status.updated = (Get-Date).ToString('o')
        Write-Json $StatusFile $script:Status
    } catch { }
}

function Get-Repos {
    $v = Read-Json $ReposFile
    $list = New-Object System.Collections.ArrayList
    if ($v) { foreach ($p in @($v)) { foreach ($q in @($p)) { if ($q) { [void]$list.Add($q) } } } }
    return ,$list
}

function Save-Repos($List) {
    if (Test-Path $ReposFile) { Copy-Item $ReposFile "$ReposFile.bak" -Force }
    Write-Json $ReposFile @($List | ForEach-Object { $_ })
}

function Get-State {
    $h = @{}
    $v = Read-Json $StateFile
    if ($v) { foreach ($p in $v.PSObject.Properties) { $h[$p.Name] = [string]$p.Value } }
    return $h
}

function Save-State($State) { Write-Json $StateFile $State }

function Set-Prop($Obj, [string]$Name, $Value) {
    $Obj | Add-Member -NotePropertyName $Name -NotePropertyValue $Value -Force
}

function Get-Prop($Obj, [string]$Name) {
    if ($Obj.PSObject.Properties[$Name]) { return $Obj.$Name }
    return $null
}

function Get-Key($Repo) { return ([string]$Repo.key).ToLower() }

function Update-Auth {
    $s = Get-Settings
    $token = [string](Get-Setting $s 'token' '')
    if ($token) { $script:Token = $token.Trim(); $script:Status.auth = 'token'; return }
    $script:Token = $null
    $script:Status.auth = 'none'
    if (Get-Command gh -ErrorAction SilentlyContinue) {
        $t = gh auth token 2>$null
        if ($LASTEXITCODE -eq 0 -and $t) { $script:Token = ([string]$t).Trim(); $script:Status.auth = 'gh' }
    }
}

function Invoke-GitHub([string]$Method, [string]$Path, $Body = $null) {
    $headers = @{ 'User-Agent' = 'PortTracker'; 'Accept' = 'application/vnd.github+json' }
    if ($script:Token) { $headers['Authorization'] = "Bearer $($script:Token)" }
    $call = @{ Uri = "https://api.github.com$Path"; Method = $Method; Headers = $headers; TimeoutSec = 30; UseBasicParsing = $true }
    if ($null -ne $Body) { $call.Body = [Text.Encoding]::UTF8.GetBytes(($Body | ConvertTo-Json -Depth 5 -Compress)); $call.ContentType = 'application/json' }
    return Invoke-RestMethod @call
}

function Get-RepoMeta([string]$Key) {
    try {
        return [pscustomobject]@{ ok = $true; code = 200; meta = (Invoke-GitHub 'GET' "/repos/$Key") }
    } catch {
        $code = 0
        try { $code = [int]$_.Exception.Response.StatusCode } catch { }
        return [pscustomobject]@{ ok = $false; code = $code; meta = $null }
    }
}

function Test-GitHubUrl([string]$Url) { return $Url -match '^https?://(www\.)?github\.com/' }

function Get-Remote($R) {
    $n = [string](Get-Prop $R 'remote')
    if ($n) { return $n }
    return 'origin'
}

function Get-Host([string]$Url) {
    if ($Url -match '^[a-z]+://([^/]+)') { return $matches[1].ToLower() }
    return ''
}

function Format-GitUrl([string]$Url) {
    return (($Url.Trim() -replace '^[a-z]+://', '').TrimEnd('/') -replace '\.git$', '').ToLower()
}

function Find-MirrorUrls([string]$Text) {
    $found = New-Object System.Collections.ArrayList
    if (-not $Text) { return ,$found }
    $rx = '(?i)\bmirror(?:ed)?\b(?:\s+(?:of|from))?\s*:?\s*[<(\[`*]*(?<scheme>[a-z][a-z0-9+.-]*://)?(?<host>(?:[a-z0-9-]+\.)+[a-z]{2,})(?<path>(?:/[\w.~-]+){2,})'
    foreach ($m in [regex]::Matches($Text, $rx)) {
        $scheme = $m.Groups['scheme'].Value.ToLower()
        if ($scheme -and $scheme -ne 'https://') { continue }
        $hostName = $m.Groups['host'].Value.ToLower()
        if ($hostName -match '(^|\.)github\.com$') { continue }
        $path = ($m.Groups['path'].Value.TrimEnd('.') -replace '\.git$', '')
        $url = "https://$hostName$path"
        if (-not ($found | Where-Object { (Format-GitUrl $_) -eq (Format-GitUrl $url) })) { [void]$found.Add($url) }
    }
    return ,$found
}

function Find-HomepageUrl([string]$Homepage) {
    $h = "$Homepage".Trim()
    if ($h -notmatch '^https://(?<host>(?:[a-z0-9-]+\.)+[a-z]{2,})(?<path>(?:/[\w.~-]+){2,})/?$') { return '' }
    if ($matches['host'] -match '(^|\.)github\.(com|io)$') { return '' }
    return ('https://{0}{1}' -f $matches['host'].ToLower(), ($matches['path'] -replace '\.git$', ''))
}

function Get-ReadmeTop($R) {
    if (-not $R.clone -or -not (Test-Path (Join-Path $R.clone '.git'))) { return '' }
    $rev = "$(Get-Remote $R)/$($R.branch)"
    git -C $R.clone rev-parse --verify --quiet $rev 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) { $rev = 'HEAD' }
    foreach ($name in @('README.md', 'README', 'README.txt', 'readme.md', 'Readme.md')) {
        $t = @(git -C $R.clone show "${rev}:$name" 2>$null)
        if ($LASTEXITCODE -eq 0 -and $t.Count) { return (($t | Select-Object -First 60) -join "`n") }
    }
    return ''
}

function Find-MirrorsOnGitHub([string]$Key) {
    $votes = [ordered]@{}
    $who = @{}
    try {
        $q = [uri]::EscapeDataString("`"$Key`" in:description fork:true")
        $res = Invoke-GitHub 'GET' "/search/repositories?q=$q&per_page=50"
    } catch { return @() }
    foreach ($it in @($res.items)) {
        if (-not $it -or -not $it.fork) { continue }
        foreach ($u in (Find-MirrorUrls ([string]$it.description))) {
            $n = Format-GitUrl $u
            if (-not $votes.Contains($n)) { $votes[$n] = 0; $who[$n] = [pscustomobject]@{ url = $u; repo = [string]$it.full_name } }
            $votes[$n]++
        }
    }
    $best = @($votes.Keys | Sort-Object { -$votes[$_] } | Select-Object -First 3)
    $out = @()
    foreach ($n in $best) {
        $m = Get-RepoMeta $who[$n].repo
        if (-not $m.ok) { if ($m.code -eq 403 -or $m.code -eq 429) { break } continue }
        $parents = @([string]$m.meta.parent.full_name, [string]$m.meta.source.full_name) | Where-Object { $_ }
        if ($parents | Where-Object { $_ -ieq $Key }) { $out += $who[$n].url }
        else { Write-Log "    ${Key}: $($who[$n].repo) names $($who[$n].url) as the real host, but it is not a fork of $Key; not used" }
    }
    return $out
}

function Test-RealHost($R, [string]$Url, [string]$Commit) {
    $out = @(git ls-remote --symref $Url 2>$null)
    if ($LASTEXITCODE -ne 0 -or -not $out.Count) { return $null }
    $heads = @{}
    $default = ''
    foreach ($line in $out) {
        if ("$line" -match '^ref: refs/heads/(\S+)\s+HEAD$') { $default = $matches[1]; continue }
        if ("$line" -match '^([0-9a-f]{40})\s+refs/heads/(\S+)$') { $heads[$matches[2]] = $matches[1] }
    }
    $branch = if ($heads.ContainsKey([string]$R.branch)) { [string]$R.branch } elseif ($default -and $heads.ContainsKey($default)) { $default } else { '' }
    if (-not $branch) { return $null }
    if (-not $Commit) { return $null }
    if ($heads[$branch] -eq $Commit) { return $branch }
    $tmp = 'refs/port-tracker/real-host-check'
    git -C $R.clone fetch --quiet --no-tags $Url "+refs/heads/${branch}:$tmp" 2>$null
    $fetched = $LASTEXITCODE -eq 0
    $has = $false
    if ($fetched) {
        git -C $R.clone merge-base --is-ancestor $Commit $tmp 2>$null
        $has = $LASTEXITCODE -eq 0
    }
    git -C $R.clone update-ref -d $tmp 2>$null
    if ($has) { return $branch }
    return $null
}

function Get-RemoteFor($R, [string]$Url) {
    $names = @(git -C $R.clone remote 2>$null)
    foreach ($n in $names) {
        $u = [string](git -C $R.clone remote get-url $n 2>$null)
        if ($u -and (Format-GitUrl $u) -eq (Format-GitUrl $Url)) { return $n }
    }
    $base = (Get-Host $Url) -replace '[^\w.-]', '-'
    if (-not $base) { $base = 'real-host' }
    $name = $base
    for ($i = 2; $names -contains $name; $i++) { $name = "$base-$i" }
    git -C $R.clone remote add $name $Url 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    return $name
}

function Move-Tracking($R, [string]$Remote, [string]$Branch) {
    if ($Branch -ne $R.branch) {
        $on = git -C $R.clone branch --show-current 2>$null
        $dirty = git -C $R.clone status --porcelain --untracked-files=no --ignore-submodules=all 2>$null
        if ($on -eq $R.branch -and -not $dirty) { git -C $R.clone checkout --quiet -B $Branch --track "$Remote/$Branch" 2>$null; return }
    }
    git -C $R.clone rev-parse --verify --quiet "refs/heads/$Branch" 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) { git -C $R.clone branch --quiet --set-upstream-to="$Remote/$Branch" $Branch 2>$null }
}

function Restore-Mirror($R, $All, $State) {
    $mirror = [string](Get-Prop $R 'mirror')
    if (-not $mirror -or -not $R.clone -or -not (Test-Path (Join-Path $R.clone '.git'))) { return $false }
    $out = @(git ls-remote --symref $mirror 2>$null)
    if ($LASTEXITCODE -ne 0 -or -not $out.Count) { return $false }
    $heads = @{}
    $default = ''
    foreach ($line in $out) {
        if ("$line" -match '^ref: refs/heads/(\S+)\s+HEAD$') { $default = $matches[1]; continue }
        if ("$line" -match '^([0-9a-f]{40})\s+refs/heads/(\S+)$') { $heads[$matches[2]] = $matches[1] }
    }
    $branch = if ($heads.ContainsKey([string]$R.branch)) { [string]$R.branch } elseif ($default -and $heads.ContainsKey($default)) { $default } else { '' }
    if (-not $branch) { return $false }
    $remote = Get-RemoteFor $R $mirror
    if (-not $remote) { return $false }
    git -C $R.clone fetch --quiet $remote $branch 2>$null
    if ($LASTEXITCODE -ne 0) { return $false }
    git -C $R.clone merge-base --is-ancestor "$remote/$branch" HEAD 2>$null
    if ($LASTEXITCODE -eq 0) { $State[(Get-Key $R)] = [string](git -C $R.clone rev-parse "$remote/$branch" 2>$null); Save-State $State }
    Move-Tracking $R $remote $branch
    $old = [string]$R.url
    $R.url = $mirror
    $R.branch = $branch
    if ($remote -eq 'origin') { $R.PSObject.Properties.Remove('remote') } else { Set-Prop $R 'remote' $remote }
    foreach ($p in 'mirror', 'gone', 'dmca', 'mirror_checked') { $R.PSObject.Properties.Remove($p) }
    Save-Repos $All
    Write-Log "=== FELL BACK: $($R.key) -> $mirror; the real host $old is gone, so its GitHub mirror is followed again; the copy at $($R.clone) fetches from remote '$remote' ==="
    return $true
}

function Find-RealHost($R, $All, $State, $Meta, [bool]$Search) {
    if (-not $R.clone -or -not (Test-Path (Join-Path $R.clone '.git'))) { return $false }
    $key = Get-Key $R
    $commit = $State[$key]
    if (-not $commit) { $commit = [string](git -C $R.clone rev-parse --verify --quiet "$(Get-Remote $R)/$($R.branch)" 2>$null) }
    if (-not $commit) { $commit = [string](git -C $R.clone rev-parse HEAD 2>$null) }
    $tries = New-Object System.Collections.ArrayList
    $add = { param($u, $why) if ($u -and -not ($tries | Where-Object { (Format-GitUrl $_.url) -eq (Format-GitUrl $u) })) { [void]$tries.Add([pscustomobject]@{ url = $u; why = $why }) } }
    if ($Meta) {
        foreach ($u in (Find-MirrorUrls ([string]$Meta.description))) { & $add $u 'its GitHub description names it' }
        & $add (Find-HomepageUrl ([string]$Meta.homepage)) 'its GitHub homepage points at it'
    }
    foreach ($u in (Find-MirrorUrls (Get-ReadmeTop $R))) { & $add $u 'its README names it' }
    if ($Search -and -not $tries.Count) {
        foreach ($u in (Find-MirrorsOnGitHub ([string]$R.key))) { & $add $u 'forks of it on GitHub name it' }
    }
    foreach ($t in @($tries | Select-Object -First 4)) {
        $branch = Test-RealHost $R $t.url $commit
        if (-not $branch) { Write-Log "    $($R.key): $($t.url) is named as the real host ($($t.why)), but it does not have this history; not followed"; continue }
        $remote = Get-RemoteFor $R $t.url
        if (-not $remote) { Write-Log "ERROR $($R.key): could not add $($t.url) to the copy at $($R.clone)"; return $false }
        git -C $R.clone fetch --quiet $remote $branch 2>$null
        if ($LASTEXITCODE -ne 0) { Write-Log "ERROR $($R.key): could not fetch from $($t.url) (will try again)"; return $false }
        Move-Tracking $R $remote $branch
        $old = [string]$R.url
        if (Test-GitHubUrl $old) { Set-Prop $R 'mirror' $old }
        $R.url = $t.url
        $R.branch = $branch
        Set-Prop $R 'remote' $remote
        $R.PSObject.Properties.Remove('gone'); $R.PSObject.Properties.Remove('dmca'); $R.PSObject.Properties.Remove('mirror_checked')
        Save-Repos $All
        Write-Log "=== REAL HOST: $($R.key) -> $($t.url) ($($t.why)); GitHub $old was a mirror; the copy at $($R.clone) now fetches from remote '$remote' ==="
        return $true
    }
    return $false
}

function Get-RemoteHeads($Repos) {
    $heads = @{}
    if (-not $script:Token) { return $heads }
    $ask = @($Repos | Where-Object { $_.branch -and (Test-GitHubUrl $_.url) -and -not (Get-Prop $_ 'gone') -and -not (Get-Prop $_ 'dmca') -and -not (Get-Prop $_ 'paused') })
    for ($i = 0; $i -lt $ask.Count; $i += 50) {
        $chunk = @($ask[$i..([Math]::Min($i + 50, $ask.Count) - 1)])
        $parts = for ($j = 0; $j -lt $chunk.Count; $j++) {
            $owner, $name = ([string]$chunk[$j].key) -split '/', 2
            'r{0}: repository(owner: "{1}", name: "{2}") {{ nameWithOwner defaultBranchRef {{ name }} ref(qualifiedName: "refs/heads/{3}") {{ target {{ oid }} }} }}' -f $j, $owner, $name, $chunk[$j].branch
        }
        try { $data = (Invoke-GitHub 'POST' '/graphql' @{ query = "query { $($parts -join ' ') }" }).data } catch { continue }
        if (-not $data) { continue }
        for ($j = 0; $j -lt $chunk.Count; $j++) {
            $x = $data."r$j"
            if (-not $x) { continue }
            $oid = if ($x.ref -and $x.ref.target.oid) { [string]$x.ref.target.oid } else { '' }
            $default = if ($x.defaultBranchRef) { [string]$x.defaultBranchRef.name } else { '' }
            $heads[(Get-Key $chunk[$j])] = [pscustomobject]@{ Default = $default; Oid = $oid; Name = [string]$x.nameWithOwner }
        }
    }
    return $heads
}

function Rename-Repo($R, [string]$NewFull, $All, $State) {
    $old = [string]$R.key
    if (-not $NewFull -or $NewFull -cnotmatch '^[\w.-]+/[\w.-]+$' -or $NewFull -ceq $old) { return $false }
    $oldKey = $old.ToLower(); $newKey = $NewFull.ToLower()
    if ($newKey -ne $oldKey -and ($All | Where-Object { $_ -ne $R -and (Get-Key $_) -eq $newKey })) {
        Write-Log "    ${old}: GitHub now calls it $NewFull, which is followed already; left as it is"
        return $false
    }
    $oldUrl = [string]$R.url
    $R.key = $NewFull
    $R.url = "https://github.com/$NewFull"
    $was = @(@(Get-Prop $R 'renamed_from') | Where-Object { $_ -and $_.name -ne $NewFull })
    Set-Prop $R 'renamed_from' @($was + [pscustomobject]@{ name = $old; until = (Get-Date -Format 'yyyy-MM-ddTHH:mm:sszzz') })
    if ($R.clone -and (Test-Path (Join-Path $R.clone '.git'))) {
        $origin = [string](git -C $R.clone remote get-url origin 2>$null)
        $plain = $origin.Trim().TrimEnd('/') -replace '\.git$', ''
        if ($plain -ieq $oldUrl.TrimEnd('/') -or $plain -ieq "https://github.com/$old") { git -C $R.clone remote set-url origin $R.url 2>$null }
    }
    if ($newKey -ne $oldKey -and $State.ContainsKey($oldKey)) { $State[$newKey] = $State[$oldKey]; $State.Remove($oldKey); Save-State $State }
    Save-Repos $All
    Write-Log "=== RENAMED: $old -> $NewFull on GitHub; the copy at $($R.clone) stays where it is ==="
    return $true
}

function Find-Renames($All, $Heads, $State, [bool]$Hourly) {
    $moved = $false
    if ($script:Token) {
        foreach ($r in @($All)) {
            $h = $Heads[(Get-Key $r)]
            if ($h -and $h.Name -and (Rename-Repo $r $h.Name $All $State)) { $Heads[(Get-Key $r)] = $h; $moved = $true }
        }
        return $moved
    }
    if (-not $Hourly) { return $false }
    $list = @($All | Where-Object { (Test-GitHubUrl $_.url) -and -not (Get-Prop $_ 'gone') -and -not (Get-Prop $_ 'dmca') -and -not (Get-Prop $_ 'paused') })
    if (-not $list.Count) { return $false }
    for ($n = 0; $n -lt [Math]::Min(10, $list.Count); $n++) {
        $script:RenameAt = ([int]$script:RenameAt + 1) % $list.Count
        $r = $list[$script:RenameAt]
        $m = Get-RepoMeta (Get-Key $r)
        if ($m.code -eq 403 -or $m.code -eq 429) { break }
        if ($m.ok -and $m.meta.full_name -and (Rename-Repo $r ([string]$m.meta.full_name) $All $State)) { $moved = $true }
    }
    return $moved
}

function Set-Result([string]$Id, [bool]$Ok, [string]$Text) {
    if (-not $Id) { return }
    try {
        $all = [ordered]@{}
        $v = Read-Json $ResultsFile
        if ($v) { foreach ($p in $v.PSObject.Properties) { $all[$p.Name] = $p.Value } }
        $all[$Id] = [ordered]@{ ok = $Ok; text = $Text; at = (Get-Date).ToString('o') }
        while ($all.Count -gt 100) { $all.RemoveAt(0) }
        Write-Json $ResultsFile $all
    } catch { }
}

function Test-Inside([string]$Path, [string]$Root) {
    if (-not $Path -or -not $Root) { return $false }
    try {
        $p = [IO.Path]::GetFullPath($Path).TrimEnd('\') + '\'
        $r = [IO.Path]::GetFullPath($Root).TrimEnd('\') + '\'
        return $p.StartsWith($r, [StringComparison]::OrdinalIgnoreCase) -and $p -ne $r
    } catch { return $false }
}

function Get-CloneFolder([string]$Root, [string]$Owner, [string]$Name, $Repos) {
    $taken = @{}
    foreach ($r in $Repos) { if ($r.clone) { $taken[([string]$r.clone).ToLower()] = $true } }
    foreach ($f in @((Join-Path $Root $Name), (Join-Path $Root "$Name-$Owner"))) {
        if (-not (Test-Path $f) -and -not $taken.ContainsKey($f.ToLower())) { return $f }
    }
    return $null
}

function Add-Repo([string]$Key, [string]$Id, $Repos) {
    $Key = $Key.Trim().Trim('/').ToLower()
    if ($Key -notmatch '^[\w.-]+/[\w.-]+$') { Set-Result $Id $false 'not an owner/repo name'; return $false }
    if ($Repos | Where-Object { (Get-Key $_) -eq $Key }) { Set-Result $Id $true 'already followed'; return $false }
    $root = [string](Get-Setting (Get-Settings) 'clones_dir' '')
    if (-not $root) { Set-Result $Id $false 'no folder for copies is set'; return $false }
    New-Item -ItemType Directory -Force $root | Out-Null
    Set-Status 'cloning' "looking up $Key"
    $m = Get-RepoMeta $Key
    if (-not $m.ok) {
        if ($m.code -eq 404) { Set-Result $Id $false 'not found on GitHub (or private)' }
        elseif ($m.code -eq 403 -or $m.code -eq 429) { Set-Result $Id $false 'GitHub refused the lookup (rate limit); sign in to GitHub and try again' }
        else { Set-Result $Id $false 'GitHub could not be reached; try again' }
        return $false
    }
    $meta = $m.meta
    if ($meta.private -or $meta.disabled) { Set-Result $Id $false 'private or disabled'; return $false }
    $full = [string]$meta.full_name
    if ($Repos | Where-Object { (Get-Key $_) -eq $full.ToLower() }) { Set-Result $Id $true "already followed (as $full)"; return $false }
    $owner, $name = $full -split '/', 2
    $folder = Get-CloneFolder $root $owner $name $Repos
    if (-not $folder) { Set-Result $Id $false "folders $name and $name-$owner both exist in $root"; return $false }
    Set-Status 'cloning' $full
    $env:GIT_LFS_SKIP_SMUDGE = '1'
    git clone --quiet --branch $meta.default_branch "https://github.com/$full" $folder 2>$null
    $ok = ($LASTEXITCODE -eq 0) -and (Test-Path (Join-Path $folder '.git'))
    Remove-Item Env:GIT_LFS_SKIP_SMUDGE -ErrorAction SilentlyContinue
    if (-not $ok) {
        if (Test-Path $folder) { Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue }
        Set-Result $Id $false 'the clone failed; try again'
        return $false
    }
    [void]$Repos.Add([pscustomobject]@{ key = $full; url = "https://github.com/$full"; branch = [string]$meta.default_branch; clone = $folder; paths = @(); paused = $false })
    Save-Repos $Repos
    $state = Get-State
    $state[$full.ToLower()] = [string](git -C $folder rev-parse HEAD 2>$null)
    Save-State $state
    Write-Log ("=== NEW CLONE: {0} (added) into {1}, branch {2} ===" -f $full, $folder, $meta.default_branch)
    $r = $Repos[$Repos.Count - 1]
    if (Find-RealHost $r $Repos $state $meta $false) {
        Set-Result $Id $true "copied into $folder; GitHub is a mirror, so it follows $($r.url)"
        return $true
    }
    Set-Result $Id $true "copied into $folder"
    return $true
}

function Invoke-Requests {
    if (-not (Test-Path $RequestsFile)) { return @() }
    $taking = "$RequestsFile.taking"
    try { Move-Item $RequestsFile $taking -Force -ErrorAction Stop } catch { return @() }
    $lines = @(Get-Content $taking -Encoding UTF8 | Where-Object { $_.Trim() })
    Remove-Item $taking -ErrorAction SilentlyContinue
    $repos = Get-Repos
    $news = @()
    foreach ($line in $lines) {
        try { $q = $line | ConvertFrom-Json } catch { continue }
        $id = [string](Get-Prop $q 'id')
        $key = ([string](Get-Prop $q 'repo')).ToLower()
        $op = [string](Get-Prop $q 'op')
        if ($op -eq 'add') {
            Write-Log "added by hand: $(Get-Prop $q 'repo')"
            if (Add-Repo ([string](Get-Prop $q 'repo')) $id $repos) { $news += "cloned $(Get-Prop $q 'repo')" }
            continue
        }
        $r = $repos | Where-Object { (Get-Key $_) -eq $key } | Select-Object -First 1
        if (-not $r) { Set-Result $id $false 'not in the list'; continue }
        switch ($op) {
            'remove' {
                $repos.Remove($r)
                Save-Repos $repos
                $state = Get-State; $state.Remove($key); Save-State $state
                $text = 'no longer followed; the copy was kept'
                if ((Get-Prop $q 'delete') -eq $true) {
                    $root = [string](Get-Setting (Get-Settings) 'clones_dir' '')
                    $inside = (Test-Inside $r.clone $root) -or ((Get-Prop $r 'clone_root') -and (Test-Inside $r.clone $r.clone_root))
                    if ((Test-Path (Join-Path $r.clone '.git')) -and $inside) {
                        Remove-Item $r.clone -Recurse -Force -ErrorAction SilentlyContinue
                        $text = if (Test-Path $r.clone) { 'no longer followed; the copy could not be fully deleted' } else { 'no longer followed; the copy was deleted' }
                    } else { $text = 'no longer followed; the copy was kept (it is outside the copies folder)' }
                }
                Write-Log "removed: $($r.key) ($text)"
                Set-Result $id $true $text
            }
            'pause' { Set-Prop $r 'paused' $true; Save-Repos $repos; Write-Log "paused: $($r.key)"; Set-Result $id $true 'paused' }
            'resume' { Set-Prop $r 'paused' $false; Save-Repos $repos; Write-Log "resumed: $($r.key)"; Set-Result $id $true 'resumed' }
            'paths' {
                $paths = @(@(Get-Prop $q 'paths') | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
                Set-Prop $r 'paths' $paths; Save-Repos $repos
                Set-Result $id $true $(if ($paths.Count) { "watching $($paths.Count) path(s)" } else { 'no watched paths' })
            }
            'branch' {
                $b = ([string](Get-Prop $q 'branch')).Trim()
                if (-not $b) { Set-Result $id $false 'no branch given'; break }
                git ls-remote --exit-code $r.url "refs/heads/$b" 2>$null | Out-Null
                if ($LASTEXITCODE -ne 0) { Set-Result $id $false "the repository has no branch '$b'"; break }
                $dirty = git -C $r.clone status --porcelain --untracked-files=no --ignore-submodules=all 2>$null
                if ($dirty) { Set-Result $id $false 'the copy has local changes; branch not changed'; break }
                $rm = Get-Remote $r
                git -C $r.clone fetch --quiet $rm "+refs/heads/${b}:refs/remotes/$rm/$b" 2>$null
                git -C $r.clone checkout --quiet -B $b --track "$rm/$b" 2>$null
                if ($LASTEXITCODE -ne 0) { Set-Result $id $false 'the copy could not switch branch'; break }
                $r.branch = $b; Set-Prop $r 'branch_fixed' $true; Save-Repos $repos
                $state = Get-State; $state[$key] = [string](git -C $r.clone rev-parse HEAD 2>$null); Save-State $state
                Write-Log "branch: $($r.key) now follows '$b'"
                Set-Result $id $true "following '$b'"
            }
            'find-host' {
                if (-not (Test-GitHubUrl $r.url)) { Set-Result $id $true "already follows $($r.url)"; break }
                Write-Log "find the real host: $($r.key)"
                Set-Status 'checking' "$($r.key): looking for its real Git host"
                $m = Get-RepoMeta $key
                if (-not $m.ok -and $m.code -ne 404) { Set-Result $id $false 'GitHub could not be reached; try again'; break }
                $state = Get-State
                if (Find-RealHost $r $repos $state $m.meta (-not $m.ok)) { Set-Result $id $true "GitHub is a mirror; now follows $($r.url)"; break }
                Set-Result $id $true 'no other Git host found; it stays on GitHub'
            }
            default { Set-Result $id $false "unknown request '$op'" }
        }
    }
    return $news
}

function Update-Clone($R, [string]$PrevRemote) {
    $on = git -C $R.clone branch --show-current 2>$null
    if ($on -ne $R.branch) { return "not updated: the copy is on '$on', not '$($R.branch)'" }
    if (git -C $R.clone status --porcelain --untracked-files=no --ignore-submodules=all 2>$null) { return 'not updated: the copy has local changes' }
    $rm = Get-Remote $R
    git -C $R.clone merge --ff-only --quiet "$rm/$($R.branch)" 2>$null
    if ($LASTEXITCODE -ne 0) {
        $head = git -C $R.clone rev-parse HEAD 2>$null
        if ($PrevRemote -and $head -eq $PrevRemote) {
            git -C $R.clone reset --quiet --hard "$rm/$($R.branch)" 2>$null
            if ($LASTEXITCODE -eq 0) {
                if (Test-Path (Join-Path $R.clone '.gitmodules')) { git -C $R.clone submodule update --init --quiet 2>$null }
                return "updated to $(Short (git -C $R.clone rev-parse HEAD)) (upstream rewrote its history)"
            }
        }
        return 'not updated: not a fast-forward'
    }
    if (Test-Path (Join-Path $R.clone '.gitmodules')) { git -C $R.clone submodule update --init --quiet 2>$null }
    return "updated to $(Short (git -C $R.clone rev-parse HEAD))"
}

function Test-Repos {
    $state = Get-State
    $news = @()
    $all = Get-Repos
    Set-Status 'checking' 'asking GitHub for every branch' 0 $all.Count
    $heads = Get-RemoteHeads $all
    $hourly = -not $script:HeldCheckedAt -or ((Get-Date) - $script:HeldCheckedAt).TotalMinutes -ge 60
    if ($hourly) { $script:HeldCheckedAt = Get-Date }
    [void](Find-Renames $all $heads $state $hourly)
    $i = 0
    foreach ($r in $all) {
        $i++
        $key = Get-Key $r
        Set-Status 'checking' $r.key $i $all.Count
        if (Get-Prop $r 'paused') { continue }
        $gone = Get-Prop $r 'gone'
        $dmca = Get-Prop $r 'dmca'
        if (($gone -or $dmca) -and -not $hourly) { continue }
        if (-not (Test-Path $r.clone)) { Write-Log "ERROR $($r.key): no copy at $($r.clone) (skipped)"; continue }
        $h = $heads[$key]
        if ($h -and $h.Oid -and $h.Default -eq $r.branch -and $state[$key] -eq $h.Oid -and (git -C $r.clone rev-parse HEAD 2>$null) -eq $h.Oid) { continue }
        $onGitHub = Test-GitHubUrl $r.url
        $where = if ($onGitHub) { 'GitHub' } else { Get-Host $r.url }
        $out = git ls-remote --symref $r.url HEAD "refs/heads/$($r.branch)" 2>&1
        $ok = $LASTEXITCODE -eq 0
        $text = ($out | Out-String)
        $lines = @($out | Where-Object { $_ -is [string] -and $_ -notmatch '^ref: |\sHEAD$' })
        if ((-not $ok -or -not $lines) -and $text -match 'DMCA|unavailable for legal reasons') {
            if (-not $dmca) { Set-Prop $r 'dmca' (Get-Date -Format 'yyyy-MM-dd HH:mm'); Save-Repos $all; Write-Log "=== TAKEN DOWN (DMCA): $($r.key) ($($r.url)); the copy at $($r.clone) is kept; checked again once an hour ===" }
            continue
        }
        if (-not $ok -or -not $lines) {
            $notFound = $text -match 'Repository not found|repository .* not found|could not read Username|Authentication failed|returned error: 40[134]'
            if (-not $notFound) { Write-Log "ERROR $($r.key): could not reach $where (will try again)"; continue }
            if ($onGitHub) {
                $m = Get-RepoMeta $key
                if ($m.ok -and -not $m.meta.private -and (Rename-Repo $r ([string]$m.meta.full_name) $all $state)) { continue }
                if ($m.ok -and -not $m.meta.private) { Write-Log "    $($r.key): git said not found, but GitHub still has it (will try again)"; continue }
                if (-not $m.ok -and $m.code -ne 404) { Write-Log "ERROR $($r.key): could not reach GitHub (will try again)"; continue }
            }
            $moved = $false
            if (-not $onGitHub -and (Get-Prop $r 'mirror')) { $moved = Restore-Mirror $r $all $state }
            if (-not $moved) {
                if (-not $gone) {
                    $gone = Get-Date -Format 'yyyy-MM-dd HH:mm'
                    $also = if (Get-Prop $r 'mirror') { ' and its GitHub mirror is gone too' } else { '' }
                    Set-Prop $r 'gone' $gone; Save-Repos $all
                    Write-Log "=== GONE: $($r.key) ($($r.url)) is no longer on $where (deleted or private)$also; the copy at $($r.clone) is kept; checked again once an hour ==="
                }
                if (-not $onGitHub -or (Get-Prop $r 'mirror_checked')) { continue }
                Set-Status 'checking' "$($r.key): looking for its real Git host" $i $all.Count
                if (-not (Find-RealHost $r $all $state $null $true)) {
                    Set-Prop $r 'mirror_checked' (Get-Date -Format 'yyyy-MM-dd HH:mm'); Save-Repos $all
                    continue
                }
            }
            $gone = $null; $dmca = $null
            $out = git ls-remote --symref $r.url HEAD "refs/heads/$($r.branch)" 2>&1
            $ok = $LASTEXITCODE -eq 0
            $lines = @($out | Where-Object { $_ -is [string] -and $_ -notmatch '^ref: |\sHEAD$' })
            if (-not $ok -or -not $lines) { Write-Log "ERROR $($r.key): could not reach $(Get-Host $r.url) (will try again)"; continue }
        }
        if ($gone -or $dmca) {
            $r.PSObject.Properties.Remove('gone'); $r.PSObject.Properties.Remove('dmca'); $r.PSObject.Properties.Remove('mirror_checked'); Save-Repos $all
            Write-Log "=== BACK: $($r.key) ($($r.url)) is on $where again; followed every pass again ==="
        }
        $rm = Get-Remote $r
        $sym = @($out | Where-Object { "$_" -match '^ref: refs/heads/(\S+)\s+HEAD' }) | Select-Object -First 1
        if ($sym -match '^ref: refs/heads/(\S+)' -and $matches[1] -ne $r.branch -and -not (Get-Prop $r 'branch_fixed')) {
            $newBranch = $matches[1]
            $on = git -C $r.clone branch --show-current 2>$null
            $dirty = git -C $r.clone status --porcelain --untracked-files=no --ignore-submodules=all 2>$null
            if ($on -eq $r.branch -and -not $dirty) {
                git -C $r.clone fetch --quiet $rm "+refs/heads/${newBranch}:refs/remotes/$rm/$newBranch" 2>$null
                git -C $r.clone checkout --quiet -B $newBranch --track "$rm/$newBranch" 2>$null
                if ($LASTEXITCODE -eq 0) {
                    Write-Log "    $($r.key): default branch moved '$($r.branch)' -> '$newBranch'; the copy follows it"
                    $r.branch = $newBranch; Save-Repos $all
                    $lines = @(git ls-remote $r.url "refs/heads/$newBranch" 2>$null)
                    if (-not $lines) { continue }
                }
            }
        }
        $now = (($lines | Select-Object -First 1) -split '\s+')[0]
        $last = $state[$key]
        $recorded = $last
        if (-not $last) { $last = git -C $r.clone rev-parse HEAD 2>$null; if (-not $last) { $last = $now } }
        $head = git -C $r.clone rev-parse HEAD 2>$null
        if (-not $state[$key] -and $now -eq $last) { $state[$key] = $now }
        if ($now -eq $last -and $head -eq $now) { continue }
        git -C $r.clone fetch --quiet $rm $r.branch 2>$null
        if ($LASTEXITCODE -ne 0) { Write-Log "ERROR $($r.key): new commit $(Short $now), but the fetch failed (will try again)"; continue }
        if ($now -ne $last) {
            $commits = @(git -C $r.clone log --oneline "$last..$rm/$($r.branch)" 2>$null)
            $paths = @(@(Get-Prop $r 'paths') | Where-Object { $_ })
            $marked = @()
            if ($paths.Count) { $marked = @(git -C $r.clone log --oneline "$last..$rm/$($r.branch)" -- $paths 2>$null) }
            $tail = if ($paths.Count) { ", $($marked.Count) touch the watched paths" } else { '' }
            Write-Log "=== $($r.key): $(Short $last) -> $(Short $now), $($commits.Count) new commit(s)$tail ==="
            $show = if ($marked.Count) { $marked } else { $commits }
            $show | Select-Object -First 12 | ForEach-Object { Write-Log "    $_" }
            if ($show.Count -gt 12) { Write-Log "    ... and $($show.Count - 12) more" }
            $news += '{0} {1}{2}' -f $r.key, $commits.Count, $(if ($marked.Count) { ' (watched paths)' } else { '' })
            $state[$key] = $now
            Save-State $state
        }
        git -C $r.clone merge-base --is-ancestor "$rm/$($r.branch)" HEAD 2>$null
        $contains = ($LASTEXITCODE -eq 0)
        if ($head -ne $now -and -not $contains) {
            $result = Update-Clone $r $recorded
            if ($result -like 'updated*' -or $now -ne $last) { Write-Log "    $($r.key) copy: $result" }
        }
    }
    Save-State $state
    return $news
}

function Show-Toast([string]$Title, [string]$Text) {
    try {
        [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
        [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
        $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
        $xml.LoadXml(("<toast><visual><binding template='ToastGeneric'><text>{0}</text><text>{1}</text></binding></visual></toast>" -f
            [Security.SecurityElement]::Escape($Title), [Security.SecurityElement]::Escape($Text)))
        $appId = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
        [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($appId).Show([Windows.UI.Notifications.ToastNotification]::new($xml))
    } catch { }
}

function Save-Pass($News, [string]$Why) {
    try {
        $passes = New-Object System.Collections.ArrayList
        $v = Read-Json $PassesFile
        if ($v) { foreach ($p in @($v)) { foreach ($q in @($p)) { [void]$passes.Add($q) } } }
        [void]$passes.Add([ordered]@{ started = $script:Status.pass_started; ended = $script:Status.pass_ended; checked = $script:Status.total; news = @($News); why = $Why })
        while ($passes.Count -gt 200) { $passes.RemoveAt(0) }
        Write-Json $PassesFile @($passes.ToArray())
    } catch { }
}

function Wait-NextPass([int]$Seconds) {
    $until = (Get-Date).AddSeconds($Seconds)
    $script:Status.next_pass = $until.ToString('o')
    Set-Status 'waiting'
    $why = 'timer'
    while ((Get-Date) -lt $until) {
        Start-Sleep -Seconds 2
        if (Test-Path $CheckNowFlag) { Remove-Item $CheckNowFlag -ErrorAction SilentlyContinue; $why = 'check now'; break }
        if (Test-Path $RequestsFile) { $why = 'request'; break }
    }
    $script:Status.next_pass = $null
    return $why
}

$mutex = New-Object System.Threading.Mutex($false, $MutexName)
if (-not $mutex.WaitOne(0)) { Write-Host 'Another watcher is already running; this one exits.'; exit 0 }
try { (Get-Process -Id $PID).PriorityClass = 'Idle' } catch { }

while (-not (Get-Setting (Get-Settings) 'clones_dir' '')) {
    Set-Status 'setup' 'waiting for a folder for copies'
    Start-Sleep -Seconds 2
}

Update-Auth
Write-Log ("watching {0} repositories; GitHub sign-in: {1}" -f (Get-Repos).Count, $script:Status.auth)
$why = 'start'
do {
    Update-Auth
    $script:Status.pass_started = (Get-Date).ToString('o')
    $news = @()
    try {
        $news += @(Invoke-Requests)
        $news += @(Test-Repos)
    } catch {
        Write-Log "ERROR watcher: $($_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber) (will try again next pass)"
    }
    $script:Status.last_news = @($news)
    $script:Status.pass_ended = (Get-Date).ToString('o')
    Save-Pass $news $why
    Write-Host ('{0}  {1}' -f (Get-Date -Format 'HH:mm:ss'), $(if ($news.Count) { 'news: ' + ($news -join '; ') } else { 'no change' }))
    $s = Get-Settings
    if ($news.Count -and (Get-Setting $s 'notify' $false) -eq $true) {
        Show-Toast 'Port Tracker' ("New commits: " + (($news | Select-Object -First 4) -join ', ') + $(if ($news.Count -gt 4) { " and $($news.Count - 4) more" } else { '' }))
    }
    $minutes = [int](Get-Setting $s 'interval_min' 10)
    if ($minutes -lt 1) { $minutes = 1 }
    $why = Wait-NextPass ($minutes * 60)
} while ($true)
