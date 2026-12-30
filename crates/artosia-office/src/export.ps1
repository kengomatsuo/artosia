# Every slide of a deck as a picture, drawn by the installed PowerPoint. Paths come in the
# environment, so nothing needs quoting. Exit 3 means PowerPoint is not on this computer.
$ErrorActionPreference = 'Stop'
$out = $env:ARTOSIA_OUT
try { $app = New-Object -ComObject PowerPoint.Application } catch { [Console]::Error.WriteLine('PowerPoint is not installed'); exit 3 }
# One that nobody sees and that holds nothing is this script's to close.
$mine = -not $app.Visible -and $app.Presentations.Count -eq 0
if ($mine) { [IO.File]::WriteAllText("$out\started", '') }
$deck = $null
try {
    $deck = $app.Presentations.Open($env:ARTOSIA_PPTX, -1, -1, 0)
    # Only a deck with this mark is ever closed by the clean-up after a stop.
    $deck.Tags.Add('ARTOSIA', $env:ARTOSIA_OUT)
    $w = [int]$env:ARTOSIA_W
    $h = [int][Math]::Round($w * $deck.PageSetup.SlideHeight / $deck.PageSetup.SlideWidth)
    $shown = @($deck.Slides | Where-Object { $_.SlideShowTransition.Hidden -eq 0 })
    [IO.File]::WriteAllText("$out\total", "$($shown.Count)")
    foreach ($s in $shown) {
        if (Test-Path "$out\stop") { break }
        $name = Join-Path $out ('slide-{0:D3}' -f $s.SlideIndex)
        $title = ''; $notes = ''
        try { $title = $s.Shapes.Title.TextFrame.TextRange.Text } catch {}
        try { foreach ($n in $s.NotesPage.Shapes) { if ($n.Type -eq 14 -and $n.PlaceholderFormat.Type -eq 2) { $notes = $n.TextFrame.TextRange.Text } } } catch {}
        # The words go first, so a picture that is there always has them.
        [IO.File]::WriteAllText("$name.txt", ($title -replace '\s+', ' ') + "`n" + ($notes -replace "[\r\v]", "`n"))
        $s.Export("$name.png", 'PNG', $w, $h)
    }
} finally {
    if ($deck) { $deck.Saved = -1; $deck.Close() }
    if ($mine -and $app.Presentations.Count -eq 0 -and $app.Windows.Count -eq 0) { $app.Quit() }
}
