# One slide show in the installed PowerPoint, driven by lines on standard input and answered by
# lines on standard output (`show.rs` has both lists). It plays an untitled copy of the file, so a
# deck the person has open is never this one, and closes that copy alone.
$ErrorActionPreference = 'Stop'
$in = New-Object IO.StreamReader([Console]::OpenStandardInput())
$out = New-Object IO.StreamWriter([Console]::OpenStandardOutput())
$out.AutoFlush = $true
$app = $null; $deck = $null; $show = $null
$mine = $false
try {
    try { $app = New-Object -ComObject PowerPoint.Application } catch { $out.WriteLine('failed missing'); exit }
    # One that nobody sees and that holds nothing is this script's to close.
    $mine = -not $app.Visible -and $app.Presentations.Count -eq 0
    $deck = $app.Presentations.Open($env:ARTOSIA_PPTX, -1, -1, 0)
    $last = 0
    foreach ($s in $deck.Slides) { if ($s.SlideShowTransition.Hidden -eq 0) { $last = $s.SlideIndex } }
    $set = $deck.SlideShowSettings
    $set.ShowType = [int]$env:ARTOSIA_SHOW_TYPE
    $out.WriteLine("starting $((Get-Process POWERPNT | Select-Object -First 1).Id)")
    # PowerPoint keeps this one as the person's own choice, so it is put back.
    $presenter = $set.ShowPresenterView
    if ($presenter) { $set.ShowPresenterView = 0 }
    try { $show = $set.Run() } finally { if ($presenter) { $set.ShowPresenterView = $presenter } }
    $view = $show.View
    $start = [int]$env:ARTOSIA_START
    if ($start -gt 1) { $view.GotoSlide($start) }
    $out.WriteLine('ready')
    $at = 0
    $line = $in.ReadLineAsync()
    while ($true) {
        # The wait is on the next order. It ends by itself so that a slide turned in PowerPoint (a
        # clicker, a timed slide) and a show that was closed are told as well.
        if ($line.Wait(150)) {
            $order = $line.Result
            if ($null -eq $order -or $order -eq 'end') { break }
            $word, $value = $order -split ' '
            if ($word -eq 'next') {
                if ($view.Slide.SlideIndex -eq $last -and $view.GetClickIndex() -ge $view.GetClickCount()) { $out.WriteLine('past end') } else { $view.Next() }
            } elseif ($word -eq 'previous') {
                if ($view.CurrentShowPosition -eq 1 -and $view.GetClickIndex() -le 0) { $out.WriteLine('past start') } else { $view.Previous() }
            } elseif ($word -eq 'goto') {
                $view.GotoSlide([int]$value)
            } elseif ($word -eq 'black') {
                $view.State = $(if ($value -eq '1') { 3 } else { 1 })
            }
            $line = $in.ReadLineAsync()
        }
        $state = $view.State
        if ($state -eq 5) { break }
        # A show that lost the keyboard to Artosia pauses its clips and timings.
        if ($state -eq 2) { $view.State = 1 }
        $now = $view.Slide.SlideIndex
        if ($now -ne $at) { $at = $now; $out.WriteLine("at $at") }
    }
} catch {
    # A show or a PowerPoint the person closed fails the next call to it.
    if (-not $show) { $out.WriteLine('failed open') }
} finally {
    try { if ($show) { $show.View.Exit() } } catch {}
    try { if ($deck) { $deck.Saved = -1; $deck.Close() } } catch {}
    try { if ($mine -and $app.Presentations.Count -eq 0 -and $app.Windows.Count -eq 0) { $app.Quit() } } catch {}
    $out.WriteLine('ended')
}
