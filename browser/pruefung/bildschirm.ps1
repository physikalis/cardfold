# Baut das Hilfsprogramm, mit dem echt.mjs unter Windows das Cardfold-Fenster sieht und bedient. Nur für die
# Wegwerf-Rechner von GitHub; übersetzt wird mit dem eingebauten Windows PowerShell 5.1.
#   powershell -File bildschirm.ps1 <Ziel.exe>
# Aufruf des Ergebnisses: bildschirm.exe <Prozessnummer> bild | foto <Datei.png> | klick <x> <y> | maus <x> <y> | tippe <Text> | klein
# Die Koordinaten gelten im Inneren des Fensters. „bild“ liefert die Bildpunkte als RGB, ohne Fenster nichts.
param([Parameter(Mandatory)][string]$Ziel)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS -and $Ziel -notlike '*probe*') { throw 'Nur für die Prüfung auf GitHub.' }
Add-Type -OutputType ConsoleApplication -OutputAssembly $Ziel -ReferencedAssemblies System.Drawing, System.Windows.Forms -TypeDefinition @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms;
static class Bildschirm {
    delegate bool Ruf(IntPtr h, IntPtr p);
    [StructLayout(LayoutKind.Sequential)] struct Kasten { public int L, O, R, U; }
    [StructLayout(LayoutKind.Sequential)] struct Punkt { public int X, Y; }
    [DllImport("user32.dll")] static extern bool EnumWindows(Ruf r, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint id);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int wie);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Kasten k);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Punkt p);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr nach, int x, int y, int b, int c, uint wie);
    [DllImport("user32.dll")] static extern void mouse_event(uint was, int x, int y, int d, IntPtr e);
    static Bitmap Ablichten(int x, int y, int b, int h) { var i = new Bitmap(b, h, PixelFormat.Format24bppRgb); using (var g = Graphics.FromImage(i)) g.CopyFromScreen(x, y, 0, 0, new Size(b, h)); return i; }
    static void Klick(int x, int y) { Cursor.Position = new Point(x, y); Thread.Sleep(300); mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(50); mouse_event(4, 0, 0, 0, IntPtr.Zero); }
    [STAThread] static int Main(string[] a) {
        if (a[1] == "foto") { var s = Screen.PrimaryScreen.Bounds; using (var i = Ablichten(s.X, s.Y, s.Width, s.Height)) i.Save(a[2], ImageFormat.Png); return 0; }
        uint pid = uint.Parse(a[0]); IntPtr f = IntPtr.Zero;
        EnumWindows((h, p) => { uint i; GetWindowThreadProcessId(h, out i); var t = new StringBuilder(200); GetWindowText(h, t, 200);
            if (pid != 0 && i == pid && IsWindowVisible(h) && !IsIconic(h) && t.Length > 0 && f == IntPtr.Zero) f = h; return true; }, IntPtr.Zero);
        if (f == IntPtr.Zero) return a[1] == "bild" ? 0 : 3;
        if (a[1] == "klein") { ShowWindow(f, 6); return 0; }
        SetWindowPos(f, new IntPtr(-1), 0, 0, 0, 0, 0x13); // ganz nach vorn, ohne Lage, Größe und Fokus zu ändern
        Kasten k; GetClientRect(f, out k); var o = new Punkt(); ClientToScreen(f, ref o);
        switch (a[1]) {
            case "bild":
                Thread.Sleep(60);
                using (var i = Ablichten(o.X, o.Y, k.R, k.U)) {
                    var d = i.LockBits(new Rectangle(0, 0, k.R, k.U), ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
                    var zeile = new byte[k.R * 3]; var aus = new byte[8 + k.R * k.U * 3];
                    BitConverter.GetBytes(k.R).CopyTo(aus, 0); BitConverter.GetBytes(k.U).CopyTo(aus, 4);
                    for (int y = 0; y < k.U; y++) {
                        Marshal.Copy(IntPtr.Add(d.Scan0, y * d.Stride), zeile, 0, zeile.Length);
                        for (int x = 0, z = 8 + y * zeile.Length; x < zeile.Length; x += 3) { aus[z + x] = zeile[x + 2]; aus[z + x + 1] = zeile[x + 1]; aus[z + x + 2] = zeile[x]; }
                    }
                    i.UnlockBits(d);
                    using (var s = Console.OpenStandardOutput()) s.Write(aus, 0, aus.Length);
                }
                return 0;
            case "klick": Klick(o.X + int.Parse(a[2]), o.Y + int.Parse(a[3])); return 0;
            case "maus": Cursor.Position = new Point(o.X + int.Parse(a[2]), o.Y + int.Parse(a[3])); return 0;
            case "tippe": // Ein Klick auf die Titelleiste holt den Fokus, so wie ihn ein Mensch holt.
                Klick(o.X + k.R / 2, o.Y - 14); Thread.Sleep(600);
                foreach (char c in a[2]) { SendKeys.SendWait(c == '\n' ? "{ENTER}" : "+^%~(){}[]".IndexOf(c) < 0 ? c.ToString() : "{" + c + "}"); Thread.Sleep(60); }
                return 0;
        }
        return 2;
    }
}
'@
