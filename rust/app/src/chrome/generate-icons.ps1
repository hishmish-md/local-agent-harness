# Regenerate the fixed-size decorative glyph masks from the checked-in SVGs.
# Run on Windows using powershell.exe -STA -File generate-icons.ps1.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore,WindowsBase
$html=Get-Content (Join-Path $PSScriptRoot '../../../../apps/crew_workspace/index.html') -Raw
$glyphs=[regex]::Matches($html,'(?s)<svg class="wb-(?:brand-mark|nav-icon)".*?</svg>')
if($glyphs.Count -ne 10){throw 'Expected brand and nine navigation glyphs'}
$result=New-Object 'System.Collections.Generic.List[byte]'
foreach($glyph in $glyphs){
    [xml]$xml=$glyph.Value
    $size=if($xml.svg.class -eq 'wb-brand-mark'){32}else{18}
    $pen=[Windows.Media.Pen]::new([Windows.Media.Brushes]::White,1.8)
    $pen.StartLineCap=$pen.EndLineCap='Round';$pen.LineJoin='Round'
    $draw=[Windows.Media.DrawingVisual]::new();$dc=$draw.RenderOpen()
    $dc.PushTransform([Windows.Media.ScaleTransform]::new($size/24,$size/24))
    foreach($el in $xml.svg.ChildNodes){switch($el.LocalName){
        'path' {$dc.DrawGeometry($null,$pen,[Windows.Media.Geometry]::Parse($el.d))}
        'circle' {$dc.DrawEllipse($null,$pen,[Windows.Point]::new($el.cx,$el.cy),$el.r,$el.r)}
        'rect' {$dc.DrawRoundedRectangle($null,$pen,[Windows.Rect]::new($el.x,$el.y,$el.width,$el.height),$el.rx,$el.rx)}
        default {throw "Unsupported shape: $($el.LocalName)"}
    }}
    $dc.Pop();$dc.Close();$bmp=[Windows.Media.Imaging.RenderTargetBitmap]::new($size,$size,96,96,[Windows.Media.PixelFormats]::Pbgra32);$bmp.Render($draw)
    $px=New-Object byte[] ($size*$size*4);$bmp.CopyPixels($px,$size*4,0)
    for($i=3;$i -lt $px.Length;$i+=4){$result.Add($px[$i])}
}
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'icons.alpha'),$result.ToArray())
