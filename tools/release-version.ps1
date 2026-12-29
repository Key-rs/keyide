function Get-KeyIDEReleaseVersion([string] $Repo) {
    $manifest = Join-Path $Repo 'app\Cargo.toml'
    $text = Get-Content -LiteralPath $manifest -Raw
    $package = [regex]::Match($text, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
    $protocol = $package.Groups[1].Value

    # Cargo and older installed updaters require three numeric parts. MMDD is
    # one number there so that both dates and builds sort in release order.
    $parts = [regex]::Match($protocol, '^(?<year>[2-9][0-9]{3})\.(?<md>[1-9][0-9]{2,3})\.(?<serial>[1-9][0-9]*)(?<suffix>-(?<channel>beta|nightly)(?:\.[a-zA-Z0-9.-]+)?)?$')
    if (-not $parts.Success) {
        throw "Expected a calendar release expressed as YYYY.MMDD.N in $manifest (got '$protocol')"
    }
    $year = [int]$parts.Groups['year'].Value
    $md = [int]$parts.Groups['md'].Value
    $month = [Math]::Floor($md / 100)
    $day = $md % 100
    $date = [DateTime]::new($year, $month, $day)
    $serial = [UInt16]$parts.Groups['serial'].Value
    $numeric = $date.ToString('yyyy.MM.dd', [Globalization.CultureInfo]::InvariantCulture) + ".$serial"
    $channel = $parts.Groups['channel'].Value
    if (-not $channel) { $channel = 'stable' }
    [pscustomobject]@{
        Protocol = $protocol
        Display = $numeric + $parts.Groups['suffix'].Value
        FileVersion = $numeric
        Channel = $channel
    }
}
