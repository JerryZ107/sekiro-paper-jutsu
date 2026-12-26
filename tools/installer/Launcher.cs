using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;
using Microsoft.Win32;

class Launcher {
    const string ChangesZh =
        "【搓招设置】\n流派招式和义手忍具可通过详情页新增的第三格设置搓招键位。\n\n" +
        "【解锁条件】\n" +
        "• 游戏开局解锁纸人替伤、夺魄。\n" +
        "• 击败弦一郎后解锁心流。\n" +
        "• 获得苇名流秘籍后解锁左右侧身。\n" +
        "• 获得苇名无心流秘籍后解锁秘传一心。\n" +
        "• 击败特殊敌人后解锁心中版本。\n\n" +
        "【纸人】\n" +
        "• 提高纸人初始上限。\n" +
        "• 恶业之常时效果可提升更多纸人上限。\n" +
        "• 纸人漂流提供更多临时纸人。\n\n" +
        "【锁定视角朝向】\n可在「设置 → 视角选项」中开关锁定视角朝向：开启后始终以镜头水平前方为正面，移动与出招都走游戏原生锁定逻辑，镜头本身不锁定。冲刺回正和防御回正可单独开启，仅在未锁定且无方向输入时生效。\n\n" +
        "多周目推荐：复兴 Mod + 剑术大师 Mod";

    const string ChangesEn =
        "Combo inputs\nUse the new third slot on the details page for a Combat Art or Prosthetic Tool to set its input sequence.\n\n" +
        "Unlocks\n" +
        "• Paper Ward and Soul Reap are available from the start.\n" +
        "• Defeat Genichiro to unlock Flow.\n" +
        "• Obtain the Ashina Esoteric Text to unlock both sidesteps.\n" +
        "• Obtain the Mushin Esoteric Text to unlock One Mind.\n" +
        "• Defeat special enemies to unlock the Inner variants.\n\n" +
        "Spirit Emblems\n" +
        "• The starting Spirit Emblem cap is higher.\n" +
        "• Karma skills now raise the cap by a larger amount.\n" +
        "• The Ceremonial Tanto grants more temporary Spirit Emblems.\n\n" +
        "Camera-facing lock\nUnder Settings → Camera Options, toggle Camera-facing lock: the player always faces straight ahead of the camera's horizontal view, and movement and attacks use the game's native locked-on logic. The camera itself is not locked. Sprint and guard can independently turn you toward the camera direction when unlocked with no directional input.\n\n" +
        "Recommended for NG+: Resurrection + Sword Master";

    static void ShowChanges(Form owner, bool english) {
        using (var dialog = new Form {
            Text=owner.Text+"  ·  "+(english ? "Changelog" : "改动公告"),
            StartPosition=FormStartPosition.CenterParent, ShowInTaskbar=false,
            ClientSize=new System.Drawing.Size(510,470), MinimizeBox=false, MaximizeBox=false,
            FormBorderStyle=FormBorderStyle.FixedDialog
        }) {
            var body=new Panel {Dock=DockStyle.Fill,AutoScroll=true};
            body.Controls.Add(new Label {
                Left=20,Top=14,AutoSize=true,MaximumSize=new System.Drawing.Size(452,0),
                Font=System.Drawing.SystemFonts.MessageBoxFont,UseMnemonic=false,
                Text=english ? ChangesEn : ChangesZh
            });
            var footer=new Panel {Dock=DockStyle.Bottom,Height=46};
            var close=new Button {Text=english ? "Close" : "关闭",Left=390,Top=7,
                Width=100,Height=28,DialogResult=DialogResult.OK};
            footer.Controls.Add(close);
            dialog.Controls.Add(body);
            dialog.Controls.Add(footer);
            dialog.AcceptButton=dialog.CancelButton=close;
            dialog.ShowDialog(owner);
        }
    }

    static readonly string Self = Assembly.GetExecutingAssembly().Location;
    static bool Current(string root) {
        var watch = Path.Combine(root,"BI-data","watch.txt");
        if (!File.Exists(watch)) return false;
        var lines = File.ReadAllLines(watch);
        if (lines.Length < 10) return false;
        using (var hash = SHA256.Create())
        foreach (var line in lines) {
            var parts = line.Split('|');
            if (parts.Length != 2) return false;
            var path = Path.GetFullPath(Path.Combine(root,parts[1]));
            if (!path.StartsWith(root + "\\", StringComparison.OrdinalIgnoreCase)) return false;
            if (parts[0].StartsWith("events=")) {
                int count = Directory.Exists(path) ? Directory.GetFiles(path,"*.emevd.dcx").Length : 0;
                if (parts[0] != "events=" + count) return false;
            } else if (!File.Exists(path)) {
                if (parts[0] != "-") return false;
            } else using (var f = File.OpenRead(path)) {
                if (BitConverter.ToString(hash.ComputeHash(f)).Replace("-","") != parts[0]) return false;
            }
        }
        return true;
    }

    static int Run(string mode, string root, string lang) {
        using (var mutex = new System.Threading.Mutex(false, @"Local\BattleInstinctSetup")) {
            try {
                if (!mutex.WaitOne(0)) throw new Exception("安装器正在运行 / Setup is already running.");
            } catch (System.Threading.AbandonedMutexException) { }
            try { return Execute(mode,root,lang); }
            finally { mutex.ReleaseMutex(); }
        }
    }

    static int Execute(string mode, string root, string lang) {
        root = Path.GetFullPath(root).TrimEnd('\\');
        if (!File.Exists(Path.Combine(root,"sekiro.exe"))) throw new Exception("请选择包含 sekiro.exe 的目录。");
        if (mode == "uninstall" && Self.Equals(Path.Combine(root,"BI-Setup.exe"),StringComparison.OrdinalIgnoreCase))
            throw new Exception("请使用游戏目录外的原安装器卸载。\nRun the original installer outside the game folder to uninstall.");
        if (mode == "startup" && Current(root)) return 0;
        string temp = Path.Combine(Path.GetTempPath(),"BI-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temp);
        try {
            using (var data = Assembly.GetExecutingAssembly().GetManifestResourceStream("payload"))
            using (var zip = new ZipArchive(data)) zip.ExtractToDirectory(temp);
            var info = new ProcessStartInfo(Path.Combine(temp,"shell","pwsh.exe"),
                "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File setup.ps1") {
                WorkingDirectory=temp, UseShellExecute=false, CreateNoWindow=true,
                RedirectStandardError=true, RedirectStandardOutput=true,
                StandardOutputEncoding=Encoding.UTF8, StandardErrorEncoding=Encoding.UTF8
            };
            info.EnvironmentVariables["BI_GAME"]=root;
            info.EnvironmentVariables["BI_MODE"]=mode;
            info.EnvironmentVariables["BI_LANG"]=lang;
            info.EnvironmentVariables["BI_SELF"]=Self;
            using (var p = Process.Start(info)) {
                var output = p.StandardOutput.ReadToEndAsync();
                string err = p.StandardError.ReadToEnd();
                p.WaitForExit();
                if (p.ExitCode != 0 && !(mode == "startup" && (p.ExitCode == 10 || p.ExitCode == 11 || p.ExitCode == 12))) {
                    string log = Path.Combine(root,"BI-setup.log");
                    File.AppendAllText(log,DateTime.Now + "\r\n" + output.Result + err + "\r\n");
                    throw new Exception(err + "\r\n" + log);
                }
                return p.ExitCode;
            }
        } finally { Directory.Delete(temp,true); }
    }

    [STAThread]
    static int Main(string[] args) {
        if (args.Length > 0) {
            try { return Run(args[0],args[1],args.Length > 2 ? args[2] : "zh"); }
            catch (Exception e) { Console.Error.WriteLine(e.Message); return 1; }
        }
        Application.EnableVisualStyles();
        var form = new Form {Text="魄术  ·  SPIRIT JUTSU", Width=630, Height=255,
            StartPosition=FormStartPosition.CenterScreen, MaximizeBox=false, FormBorderStyle=FormBorderStyle.FixedDialog};
        var paths = new ComboBox {Left=22, Top=48, Width=466, DropDownStyle=ComboBoxStyle.DropDownList, DropDownWidth=720};
        Action<string> add = folder => {
            if (String.IsNullOrEmpty(folder)) return;
            string path=Path.GetFullPath(Path.Combine(folder,"sekiro.exe"));
            if (File.Exists(path) && paths.FindStringExact(path)<0) paths.Items.Add(path);
        };
        add(Path.GetDirectoryName(Self));
        string steam = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Valve\Steam","SteamPath",null) as string;
        if (!String.IsNullOrEmpty(steam)) {
            add(Path.Combine(steam,@"steamapps\common\Sekiro"));
            string vdf = Path.Combine(steam,@"steamapps\libraryfolders.vdf");
            if (File.Exists(vdf)) foreach (Match m in Regex.Matches(File.ReadAllText(vdf),@"""path""\s+""([^""]+)"""))
                add(Path.Combine(m.Groups[1].Value.Replace(@"\\",@"\"),@"steamapps\common\Sekiro"));
        }
        foreach (var d in DriveInfo.GetDrives().Where(x=>x.DriveType==DriveType.Fixed))
            foreach (var dir in new[]{"Steam","SteamLibrary",@"game\steam",@"Program Files (x86)\Steam"})
                add(Path.Combine(d.Name,dir,@"steamapps\common\Sekiro"));
        if (paths.Items.Count>0) paths.SelectedIndex=0;
        var browse=new Button {Text="浏览… Browse",Left=497,Top=46,Width=98,Height=26};
        browse.Click+=delegate {
            using (var dialog=new OpenFileDialog {Filter="Sekiro|sekiro.exe",Title="选择 sekiro.exe"}) {
                if (dialog.ShowDialog()!=DialogResult.OK) return;
                if (!Path.GetFileName(dialog.FileName).Equals("sekiro.exe",StringComparison.OrdinalIgnoreCase)) return;
                add(Path.GetDirectoryName(dialog.FileName));
                paths.SelectedIndex=paths.FindStringExact(dialog.FileName);
            }
        };
        var lang = new ComboBox {Left=22,Top=92,Width=185,DropDownStyle=ComboBoxStyle.DropDownList};
        lang.Items.AddRange(new[]{"简体中文","English"});
        lang.SelectedIndex=0;
        var changes=new Button {Text="改动公告  /  Changelog",Left=417,Top=87,Width=178,Height=30};
        changes.Click+=delegate { ShowChanges(form,lang.SelectedIndex==1); };
        var progress = new ProgressBar {Left=22,Top=188,Width=573,Height=5,Style=ProgressBarStyle.Marquee,Visible=false};
        var install=new Button {Text="安装 / 更新   Install",Left=258,Top=147,Width=160,Height=37};
        var uninstall=new Button {Text="卸载   Uninstall",Left=430,Top=147,Width=165,Height=37};
        var status=new Label {Text="请先退出游戏 / Close Sekiro",Left=22,Top=158,Width=232};
        EventHandler apply=async (sender,e)=>{
            if (paths.SelectedIndex<0) { MessageBox.Show("请选择 sekiro.exe / Select sekiro.exe"); return; }
            string folder=Path.GetDirectoryName(paths.Text), code=lang.SelectedIndex==0?"zh":"en";
            bool remove=sender==uninstall;
            if (remove && MessageBox.Show("仅卸载此目录中由安装器记录的改动？\nUninstall from\n"+folder+"?",
                form.Text,MessageBoxButtons.YesNo)!=DialogResult.Yes) return;
            progress.Visible=true;
            form.Enabled=false;
            status.Text="处理中… Working…";
            try {
                await System.Threading.Tasks.Task.Run(()=>Run(remove?"uninstall":"install",folder,code));
                string message=(remove?"卸载完成 / Uninstalled":"安装完成 / Installed")+"\n"+folder;
                if (!remove) {
                    message+="\n\n为获得最佳屏幕体验，本 Mod 会在加载时切换一次窗口，随后切回游戏界面。并非 Bug 或黑屏，请勿担忧。"
                        +"\n\nFor the best display experience, the mod briefly switches away from the game once during loading, then switches back. This is normal and does not indicate a bug or a black screen issue.";
                }
                MessageBox.Show(message);
            } catch(Exception ex) { MessageBox.Show(ex.Message,"操作停止 / Stopped"); }
            finally {progress.Visible=false; form.Enabled=true; status.Text="请先退出游戏 / Close Sekiro";}
        };
        install.Click+=apply;
        uninstall.Click+=apply;
        form.Controls.AddRange(new Control[]{new Label {Left=22,Top=20,Text="只狼游戏程序  /  Game executable",Width=222},
            new Label {Left=222,Top=95,Text="模组界面语言  /  Mod language",Width=190},
            changes,paths,browse,lang,install,uninstall,status,progress});
        form.FormClosing += (sender,e)=>{ if (!form.Enabled) e.Cancel=true; };
        Application.Run(form);
        return 0;
    }
}
