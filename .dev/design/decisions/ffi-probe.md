# .NET 10 呼叫 Rust 的成本量測

[共用領域設計](shared-rust-domain.md) · [離線圖集](desktop-atlas.html#S02)

本次在 Windows x64 上用合成資料，比較把相同數量的判定交給 C#、逐筆 FFI、整批 FFI 或先複製再整批 FFI 的差異。四條路都核對預期筆數，三個獨立程序均通過。未啟動 Board、ASP.NET Core、資料庫或圖形介面。

## 如何閱讀

每一筆為三個 32 位元無號整數，共 12 B。判斷實際修訂等於預期修訂且啟用，回傳符合筆數。四個方法共用預建的連續陣列。Each 在同一個固定範圍內每筆呼叫一次。Batch 固定後一次傳指標與筆數。Copy 先配置等長的受管理陣列並複製後才傳遞。Rust 測試函式只在同步呼叫中借用來源，不主動配置輸出。

**時間單位為每批奈秒**。各程序欄位是 11 輪「總耗時除以批次數」的中位數。每輪每條路共處理 2,097,152 筆。先暖身兩輪，每輪旋轉方法次序。最後兩欄為三個程序的中位數及各次相同的每批受管理配置。每批平均耗時的中位數不能解讀為單次請求的 P50 或 P99。

| 每批筆數 | 方法 | 程序 1 | 程序 2 | 程序 3 | 中位數 | B／批 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Managed | 3.22 | 3.32 | 3.28 | 3.28 | 0 |
| 1 | Each | 8.30 | 8.33 | 8.51 | 8.33 | 0 |
| 1 | Batch | 7.37 | 7.69 | 7.69 | 7.69 | 0 |
| 1 | Copy | 12.47 | 12.14 | 12.18 | 12.18 | 40 |
| 256 | Managed | 238.23 | 236.36 | 236.78 | 236.78 | 0 |
| 256 | Each | 638.44 | 635.44 | 635.60 | 635.60 | 0 |
| 256 | Batch | 148.91 | 148.95 | 149.08 | 148.95 | 0 |
| 256 | Copy | 308.78 | 262.76 | 270.64 | 270.64 | 3096 |
| 4096 | Managed | 3760.35 | 3660.74 | 3661.52 | 3661.52 | 0 |
| 4096 | Each | 10257.03 | 10168.55 | 10079.88 | 10168.55 | 0 |
| 4096 | Batch | 2167.38 | 2179.49 | 2164.45 | 2167.38 | 0 |
| 4096 | Copy | 4826.37 | 3908.79 | 3898.24 | 3908.79 | 49176 |

單筆時 Each 和 Batch 都只跨界一次，前者仍有迴圈。整批通常減少往返，也讓原生編譯器有機會整批最佳化。4,096 筆複製路徑的中位數跨程序有差異，不能將每一個百分比當成可重現的收益。資料長期停留於記憶體，沒有完整 DTO 映射、UTF-8 字串、JSON、業務物件、資料庫鎖、網路或排隊。此實驗也無法單獨分離語言切換的固定成本。

配置用 [GC.GetAllocatedBytesForCurrentThread](https://learn.microsoft.com/en-us/dotnet/api/system.gc.getallocatedbytesforcurrentthread?view=net-10.0) 的差值，僅包含目前執行緒新配置的受管理位元組。0 B 仍有原始陣列、.NET、原生庫與堆疊。這次沒有量 RSS、原生配置、整個服務的工作集或 macOS 記憶體。

## 重現條件

AMD Ryzen 9 3950X，Windows x64。Rust 1.101.0 stable，x86_64-pc-windows-msvc，最佳化等級 3。Roslyn 來自 .NET SDK 10.0.405，直接編譯並參考 .NET 10.0.16 的參考組件。執行階段 .NET 10.0.16，Workstation GC，`DOTNET_TieredCompilation=0`。使用同步 `DllImport`，沒有壓制 GC transition。執行時共用相同的 CPU，未固定核心或控制背景負載。

以下僅為可重現量測的短程式。原生函式信任測試程式提供的有效指標與長度，正式 ABI 須另外設計長度上限、錯誤處理、版本及生命週期。量測檔案在隔離目錄執行，不依賴產品程式碼或外部套件。

### probe.rs

```rust
#[repr(C)]
pub struct Row { actual:u32, expected:u32, active:u32 }
#[no_mangle]
pub unsafe extern "C" fn check_rows(rows:*const Row, n:usize)->u32{
    let view=std::slice::from_raw_parts(rows,n);
    let mut count=0u32;
    for r in view {count+=((r.actual==r.expected) & (r.active==1)) as u32;}
    count
}
```

### probe.cs

```csharp
using System;
using System.Runtime.InteropServices;
using System.Runtime.CompilerServices;
using System.Diagnostics;
[StructLayout(LayoutKind.Sequential)] struct Row { public uint Actual,Expected,Active; }
static unsafe class Probe {
 [DllImport("boardprobe", EntryPoint="check_rows",ExactSpelling=true,CallingConvention=CallingConvention.Cdecl)]
 static extern uint Check(Row* p,nuint count);
 [MethodImpl(MethodImplOptions.NoInlining)]
 static uint Managed(Row[] a) {
   uint count=0;
   foreach (ref readonly var r in a.AsSpan())count+=(uint)(((r.Actual==r.Expected) & (r.Active==1))?1:0);
   return count;
 }
 [MethodImpl(MethodImplOptions.NoInlining)]
 static uint Each(Row[] a) {
   uint count=0;
   fixed(Row* p=a)for(int i=0;i<a.Length;i++)count+=Check(p+i,1);
   return count;
 }
 [MethodImpl(MethodImplOptions.NoInlining)]
 static uint Batch(Row[] a) { fixed(Row* p=a)return Check(p,(nuint)a.Length); }
 [MethodImpl(MethodImplOptions.NoInlining)]
 static uint Copy(Row[] a) {
   var copy = new Row[a.Length]; a.AsSpan().CopyTo(copy);
   fixed(Row* p=copy)return Check(p,(nuint)copy.Length);
 }
 static void Main(){
  Console.WriteLine(RuntimeInformation.FrameworkDescription+" "+RuntimeInformation.OSArchitecture+" Row="+sizeof(Row)+" serverGC="+System.Runtime.GCSettings.IsServerGC);
  Func<Row[],uint>[] fs={Managed, Each, Batch, Copy};
  foreach(int n in new[]{1,256,4096}) {
   var a=new Row[n]; int expected=0;
   for(int i=0;i<n;i++){
    a[i]=new Row{Actual=(uint)i,Expected=(uint)(i+i%2),Active=(uint)(i%3==1?0:1)};
    if(i%2==0 && i%3!=1)expected++;
   }
   int iters=2097152/n;
   double[][] ns=new double[4][], alloc=new double[4][];
   for(int k=0;k<4;k++){ns[k]=new double[11];alloc[k]=new double[11];}
   for(int rep=-2;rep<11;rep++)for(int j=0;j<4;j++){
    int k=(rep+4+j)%4;var f=fs[k];uint sum=0;
    long mem=GC.GetAllocatedBytesForCurrentThread();
    long t=Stopwatch.GetTimestamp();
    for(int i=0;i<iters;i++)sum+=f(a);
    long end=Stopwatch.GetTimestamp();long bytes=GC.GetAllocatedBytesForCurrentThread()-mem;
    if(sum!=expected*iters)throw new Exception("wrong output");
    if(rep<0) continue;
    ns[k][rep]=(end-t)*1e9/Stopwatch.Frequency/iters;
    alloc[k][rep]=(double)bytes/iters;
   }
   for(int k=0;k<4;k++) {
    Array.Sort(ns[k]);Array.Sort(alloc[k]);
    Console.WriteLine($"{n} {fs[k].Method.Name} P50 ns/block={ns[k][5]:F2} [min={ns[k][0]:F2},max={ns[k][10]:F2}] B/block={alloc[k][5]:F0}");
   }
  }
 }
}
```

### 編譯與執行方式

測試時將上述兩檔和下列 `probe.runtimeconfig.json` 放在同一個獨立的 RAM disk 工作目錄。以既有 x64 MSVC 建置工具與指定工具鏈執行。下列指令假設暫存、工具快取和輸出位置均已隔離，且 `DOTNET_ROOT` 指向含對應 SDK 與 runtime 的安裝位置。

```json
{"runtimeOptions":{"tfm":"net10.0","framework":{"name":"Microsoft.NETCore.App","version":"10.0.16"}}}
```

```powershell
$env:DOTNET_TieredCompilation = '0'
$dotnet = "$env:DOTNET_ROOT\dotnet.exe"
$refs = Get-ChildItem "$env:DOTNET_ROOT\packs\Microsoft.NETCore.App.Ref\10.0.16\ref\net10.0\*.dll" |
    ForEach-Object { '-r:' + $_.FullName }
rustc --edition 2021 --crate-type cdylib -C opt-level=3 -C debuginfo=0 -o boardprobe.dll probe.rs
if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
& $dotnet "$env:DOTNET_ROOT\sdk\10.0.405\Roslyn\bincore\csc.dll" -nologo -unsafe -optimize+ -nostdlib+ -target:exe -out:probe.dll @refs probe.cs
if ($LASTEXITCODE -ne 0) { throw 'C# build failed' }
foreach ($run in 1..3) {
    & $dotnet .\probe.dll
    if ($LASTEXITCODE -ne 0) { throw 'Probe failed' }
}
```
