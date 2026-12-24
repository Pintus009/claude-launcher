# Avvia Claude Code CLI in una cartella.
# L'app Claude e MSIX: %APPDATA% reale e sotto Packages\Claude_*\LocalCache\Roaming.
# Il launcher include questo file nell'exe: sugli altri PC ne scrive una copia nella sua cartella dei dati.
# Argomenti letti a mano, senza param(): PowerShell legava "--resume <id>" di Claude allo switch -Resume
# (partiva --continue con l'id come messaggio) e --verbose/--debug, -r, -w ai propri parametri.
# Del launcher sono solo -WorkDir <cartella>, -ConfigDir <cartella dell'account>, -Exe <claude.exe scelto dal launcher>, -Ultracode e -Resume (un trattino); il resto va a claude.exe com'e.
$WorkDir = ''; $ConfigDir = ''; $ExePath = ''; $Resume = $false; $Ultra = '0'; $Rest = @()
for ($i = 0; $i -lt $args.Count; $i++) {
    if ($args[$i] -eq '-WorkDir' -and $i + 1 -lt $args.Count) { $WorkDir = $args[++$i] }
    elseif ($args[$i] -eq '-ConfigDir' -and $i + 1 -lt $args.Count) { $ConfigDir = $args[++$i] }
    elseif ($args[$i] -eq '-Exe' -and $i + 1 -lt $args.Count) { $ExePath = $args[++$i] }
    elseif ($args[$i] -eq '-Resume') { $Resume = $true }
    elseif ($args[$i] -eq '-Ultracode') { $Ultra = '1' }
    else { $Rest += $args[$i] }
}
# Cartella di configurazione dell'account scelto nel launcher (account aggiuntivi); senza, Claude Code usa la sua cartella predefinita.
if ($ConfigDir) { $env:CLAUDE_CONFIG_DIR = $ConfigDir }
# Il banner dice "ripresa" anche con --resume <id> (-Resume aggiunge invece --continue).
$Resumed = $Resume -or ($Rest -contains '--resume')
# Senza -WorkDir: la cartella sopra quella dello script (su questo PC Claude\, come prima).
if (-not $WorkDir) { $WorkDir = Split-Path $PSScriptRoot -Parent }
# Testi in italiano come l'interfaccia; in inglese solo se launcher-ui.json (accanto a questo file) dice ui.lang = en.
$it = try { (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'launcher-ui.json') -Raw -ErrorAction Stop | ConvertFrom-Json).ui.lang -ne 'en' } catch { $true }
function T([string]$en, [string]$tr) { if ($it) { $tr } else { $en } }
# claude.exe scelto dal launcher (la versione piu' alta); aprendo questo file a mano si cerca qui.
$exe = if ($ExePath) { Get-Item -LiteralPath $ExePath -ErrorAction SilentlyContinue }
$roots = @()
$roots += Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Packages') -Filter 'Claude_*' -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName 'LocalCache\Roaming\Claude\claude-code' }
# Dal 2026-10-20 l'app tiene i dati in %LOCALAPPDATA%\Claude-Data\claude_<id>.
$roots += Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Claude-Data') -Filter 'claude_*' -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName 'claude-code' }
$roots += Join-Path $env:APPDATA 'Claude\claude-code'
$roots = @($roots | Where-Object { Test-Path $_ })
# Senza cartelle Get-ChildItem cercherebbe in tutta la cartella corrente.
if (-not $exe -and $roots) { $exe = Get-ChildItem $roots -Recurse -Filter claude.exe -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1 }
# Ultima scelta: l'installazione nativa (claude install).
if (-not $exe) { $exe = Get-Item (Join-Path $env:USERPROFILE '.local\bin\claude.exe') -ErrorAction SilentlyContinue }
# Altre installazioni (es. WinGet): il primo claude.exe nel PATH.
if (-not $exe) { $c = Get-Command claude.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1; if ($c) { $exe = Get-Item $c.Source } }
# Installato con npm, pnpm o yarn: nel PATH c'e' solo claude.cmd, che dice dov'e' il pacchetto (quello di yarn ne chiama un altro).
# Il file in bin puo' essere un segnaposto di poche righe: quello vero supera 1 MB. fnm mette Node nel PATH solo dentro i terminali.
if (-not $exe) {
    $shim = { param($cmd, $end) if (Test-Path -LiteralPath $cmd) { [regex]::Matches((Get-Content -LiteralPath $cmd -Raw), '"(?:%~dp0|%dp0%)[\\/]?([^"]*?[\\/]' + $end + ')(?=[\\/"])') | ForEach-Object { Join-Path (Split-Path $cmd) $_.Groups[1].Value } } }
    $cmds = @(Get-Command claude.cmd -CommandType Application -All -ErrorAction SilentlyContinue | ForEach-Object { $_.Source })
    $cmds += @($cmds | ForEach-Object { & $shim $_ 'claude\.cmd' })
    $pkgs = @($cmds | ForEach-Object { & $shim $_ 'claude-code' })
    $pkgs += @((Join-Path $env:APPDATA 'npm'), $(if ($env:FNM_DIR) { "$env:FNM_DIR\aliases\default" }), "$env:APPDATA\fnm\aliases\default", "$env:USERPROFILE\.fnm\aliases\default") |
        Where-Object { $_ } | ForEach-Object { "$_\node_modules\@anthropic-ai\claude-code" }
    $exe = $pkgs | ForEach-Object { $p = $_; "$p\bin\claude.exe"
        foreach ($a in 'x64', 'arm64') { "$p\node_modules\@anthropic-ai\claude-code-win32-$a\claude.exe"; "$p-win32-$a\claude.exe" } } |
        ForEach-Object { Get-Item -LiteralPath $_ -ErrorAction SilentlyContinue } | Where-Object Length -gt 1MB | Select-Object -First 1
}
if (-not $exe) {
    Write-Host (T 'Claude Code not found.' 'Claude Code non trovato.') -ForegroundColor Red
    Write-Host (T 'Install it from PowerShell:  irm https://claude.ai/install.ps1 | iex' 'Installalo da PowerShell:  irm https://claude.ai/install.ps1 | iex')
    Write-Host (T 'Installed it with npm? Update it, or run "claude install" once.' 'Installato con npm? Aggiornalo, oppure esegui una volta "claude install".')
    if ($roots) { Write-Host "$(T 'Searched' 'Cercato in'): $($roots -join ', ')" -ForegroundColor DarkGray }
    Read-Host (T 'Press Enter to close' 'Premi Invio per chiudere'); exit 1
}
# -LiteralPath: con [ ] nel nome PowerShell cercherebbe un modello. Senza la cartella Claude partirebbe in quella sbagliata.
if (-not (Test-Path -LiteralPath $WorkDir -PathType Container)) {
    Write-Host "$(T 'Folder not found' 'Cartella non trovata'): $WorkDir" -ForegroundColor Red
    Read-Host (T 'Press Enter to close' 'Premi Invio per chiudere'); exit 1
}
Set-Location -LiteralPath $WorkDir
# Banner
$e = [char]27; $o = "$e[38;2;217;119;87m"; $m = "$e[38;2;139;144;160m"; $r = "$e[0m"; $b = "$e[1m"
# Riga rtk solo se installato.
$saved = if (Get-Command rtk -ErrorAction SilentlyContinue) { try { $j = rtk gain -f json 2>$null | Out-String | ConvertFrom-Json; if ($j.summary) { [string]::Format([cultureinfo]$(if ($it) { 'it-IT' } else { 'en-US' }), (T '{0:N1}M tokens with rtk ({1:N0}%)' '{0:N1}M token con rtk ({1:N0}%)'), ($j.summary.total_saved / 1e6), $j.summary.avg_savings_pct) } } catch { $null } }
$configPath = if ($env:CLAUDE_CONFIG_DIR) { Join-Path $env:CLAUDE_CONFIG_DIR 'settings.json' } else { Join-Path $env:USERPROFILE '.claude\settings.json' }
# Per l'indicatore (claude-stato.exe): cio' che Claude Code non gli dice. Modalita' = --permission-mode, altrimenti quella delle impostazioni.
$n = [array]::IndexOf($Rest, '--permission-mode')
$env:CLAUDE_LAUNCHER_MODE = if ($n -ge 0 -and $n + 1 -lt $Rest.Count) { $Rest[$n + 1] } else {
    $d = try { (Get-Content -LiteralPath $configPath -Raw -ErrorAction Stop | ConvertFrom-Json).permissions.defaultMode } catch { $null }
    if ($d) { $d } else { 'default' }
}
# Modello chiesto: l'indicatore lo confronta con quello ottenuto e il launcher nasconde quello che non funziona.
$k = [array]::IndexOf($Rest, '--model')
$env:CLAUDE_LAUNCHER_ASK = if ($k -ge 0 -and $k + 1 -lt $Rest.Count) { $Rest[$k + 1] } else { '' }
$env:CLAUDE_LAUNCHER_ULTRACODE = $Ultra
# Claude Code e altri strumenti mettono NO_COLOR ai loro figli: un launcher aperto da li' lo passerebbe qui e tutto sarebbe in bianco e nero.
# Resta solo se l'ha scelto l'utente nelle variabili di Windows.
foreach ($k in 'NO_COLOR', 'FORCE_COLOR') {
    if (-not ([Environment]::GetEnvironmentVariable($k, 'User') -or [Environment]::GetEnvironmentVariable($k, 'Machine'))) { Remove-Item "Env:$k" -ErrorAction SilentlyContinue }
}
# Barra di stato (claude-stato) e, se acceso nelle impostazioni del launcher, il comando fla: in fondo al PATH, cosi' non coprono altri programmi.
# Tutti i colori anche nella console senza Windows Terminal: Claude Code altrimenti ne usa 16.
if (-not $env:COLORTERM) { $env:COLORTERM = 'truecolor' }
$bin = Join-Path $PSScriptRoot 'bin'; $fla = Join-Path $bin 'fla'
if (Test-Path -LiteralPath $bin) { $env:PATH = "$($env:PATH.TrimEnd(';'));$bin" }
if (Test-Path -LiteralPath (Join-Path $fla 'fla.py')) {
    $env:PATH = "$env:PATH;$fla"
    $env:FLA_CACHE = Join-Path $PSScriptRoot 'statusline\cache'; $env:FLA_FLOWS = Join-Path $fla 'flow'; $env:FREELLM_STATE = Join-Path $fla 'state'
}
$env:CLAUDE_LAUNCHER_START = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
Clear-Host
Write-Host ""
Write-Host "  $o$b" -NoNewline; Write-Host ([char]0x25CF) -NoNewline; Write-Host "  Claude Code$r  $m$(if ($Rest -contains '--fork-session') { T 'session copy' 'copia della sessione' } elseif ($Resumed) { T 'resumed session' 'sessione ripresa' } else { T 'new session' 'nuova sessione' })$r"
Write-Host "  $m$([string][char]0x2500 * 46)$r"
# etichette allineate a 11 colonne in entrambe le lingue
function L([string]$en, [string]$tr) { "  $m$((T $en $tr).PadRight(11))$r" }
Write-Host "$(L 'project' 'progetto')$(Split-Path $WorkDir -Leaf)"
Write-Host "$(L 'folder' 'cartella')$WorkDir"
if ($env:CLAUDE_CONFIG_DIR) { Write-Host "$(L 'account' 'account')$env:CLAUDE_CONFIG_DIR" }
if ($saved) { Write-Host "$(L 'saved' 'risparmio')$saved" }
Write-Host "  $m$([string][char]0x2500 * 46)$r"
Write-Host ""
$a = @(); if ($Resume) { $a += '--continue' }; if ($Rest) { $a += $Rest }
& $exe.FullName @a
# Uscita con errore (es. sessione non trovata): la finestra si chiuderebbe prima di poterlo leggere. 130 e 0xC000013A = Ctrl+C.
if ($LASTEXITCODE -and $LASTEXITCODE -notin 130, -1073741510) {
    Write-Host "`n$(T 'Claude Code exited with an error' 'Claude Code è uscito con un errore') ($LASTEXITCODE)." -ForegroundColor Red
    Read-Host (T 'Press Enter to close' 'Premi Invio per chiudere')
}
