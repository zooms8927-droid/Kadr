$ErrorActionPreference = 'Stop'
$app = New-Object -ComObject PowerPoint.Application
try {
    $security = $app.AutomationSecurity
    try {
        $app.AutomationSecurity = 3
        $deck = $app.Presentations.Open($env:KADR_INPUT, -1, 0, 0)
    } finally {
        $app.AutomationSecurity = $security
    }
    $deck.SaveAs($env:KADR_OUTPUT, 32)
} finally {
    if ($deck) {
        $deck.Close()
        [void][Runtime.InteropServices.Marshal]::ReleaseComObject($deck)
    }
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($app)
}
