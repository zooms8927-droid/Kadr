$ErrorActionPreference = 'Stop'
try {
    [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
    [Console]::InputEncoding = [System.Text.UTF8Encoding]::new($false)
    Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class KadrAudioButtons {
    [StructLayout(LayoutKind.Explicit, Size=40)]
    struct Button {
        [FieldOffset(0)] public uint type;
        [FieldOffset(8)] public ushort key;
        [FieldOffset(12)] public uint flags;
    }
    [DllImport("user32.dll",SetLastError=true)]
    static extern uint SendInput(uint count, Button[] events, int size);
    public static bool Press(string action) {
        ushort key;
        switch(action) {
            case "toggle": key=0xB3; break;
            case "prev": key=0xB1; break;
            case "next": key=0xB0; break;
            default: return false;
        }
        var events=new Button[]{new Button{type=1,key=key,flags=1},new Button{type=1,key=key,flags=3}};
        return SendInput(2,events,40)==2;
    }
}
'@
    while ($null -ne ($line = [Console]::ReadLine())) {
        $request = ConvertFrom-Json -InputObject $line
        $sent = [KadrAudioButtons]::Press([string]$request.cmd)
        [Console]::WriteLine((ConvertTo-Json -InputObject @{ok=$sent} -Compress))
    }
} catch {
    [Console]::WriteLine('{"error":"failed"}')
    exit 1
}
