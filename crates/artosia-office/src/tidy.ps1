# After an export that had to be ended: closes the deck it left open, and PowerPoint itself when the
# export started it and nothing else is in it. One that does not answer is left alone, because
# the person's own unsaved work may be in it.
try { $app = [Runtime.InteropServices.Marshal]::GetActiveObject('PowerPoint.Application') } catch { exit }
foreach ($deck in @($app.Presentations)) {
    if ($deck.Tags.Item('ARTOSIA') -eq $env:ARTOSIA_OUT) { $deck.Saved = -1; $deck.Close() }
}
if ((Test-Path "$env:ARTOSIA_OUT\started") -and $app.Presentations.Count -eq 0 -and $app.Windows.Count -eq 0) { $app.Quit() }
