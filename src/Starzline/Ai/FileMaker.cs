using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Security;
using System.Text;
using System.Text.RegularExpressions;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace Starzline.Ai
{
    sealed class MadeFile { public string Name; public byte[] Bytes; public string About; }

    /// <summary>Turns collected rows or written text into a file. Only document types: Orb can't produce anything that runs.</summary>
    static class FileMaker
    {
        static readonly HashSet<string> TextTypes = new HashSet<string> { "txt", "md", "csv", "json", "html" };

        public static string SafeName(string name, string ext)
        {
            name = Regex.Replace(Regex.Replace(name ?? "", @"[/\\]", "-"), "[<>:\"|?*\\x00-\\x1f]", ""); name = Path.GetFileNameWithoutExtension(name).Trim(' ', '.', '-'); if (name.Length > 80) name = name.Substring(0, 80).Trim();
            if (name == "" || Regex.IsMatch(name, @"^(con|prn|aux|nul|com\d|lpt\d)$", RegexOptions.IgnoreCase)) name = "Orb file"; return name + "." + ext;
        }

        public static MadeFile FromText(string name, string content)
        {
            var ext = Regex.Match(name ?? "", @"\.([A-Za-z0-9]+)\s*$").Groups[1].Value.ToLowerInvariant(); if (!TextTypes.Contains(ext)) { if (ext != "" && ext.Length < 6) throw new InvalidOperationException("Text files can be .txt, .md, .csv, .json or .html. For Excel, use save_data."); ext = "txt"; }
            return new MadeFile { Name = SafeName(name, ext), Bytes = Utf8(content, ext == "csv"), About = Core.Shell.Size(Encoding.UTF8.GetByteCount(content)) };
        }

        public static MadeFile FromRows(string name, string format, List<JObject> rows, List<string> columns)
        {
            if (rows.Count == 0) throw new InvalidOperationException("There are no rows to save."); var all = rows.SelectMany(r => r.Properties().Select(p => p.Name)).Distinct().ToList(); var cols = columns != null && columns.Count > 0 ? columns.Select(c => all.FirstOrDefault(a => string.Equals(a, c, StringComparison.OrdinalIgnoreCase))).Where(c => c != null).Distinct().ToList() : all; if (cols.Count == 0) cols = all;
            byte[] b; format = (format ?? "xlsx").ToLowerInvariant().TrimStart('.'); if (format == "excel") format = "xlsx"; if (format == "markdown") format = "md";
            switch (format)
            {
                case "xlsx": b = Xlsx(rows, cols); break;
                case "csv": b = Utf8(string.Join("\r\n", new[] { string.Join(",", cols.Select(Csv)) }.Concat(rows.Select(r => string.Join(",", cols.Select(c => Csv(Cell(r, c))))))) + "\r\n", true); break;
                case "json": b = Utf8(new JArray(rows.Select(r => new JObject(cols.Select(c => new JProperty(c, r[c] ?? ""))))).ToString(Formatting.Indented), false); break;
                case "md": string M(string s) => s.Replace("|", "\\|").Replace("\n", " "); b = Utf8("| " + string.Join(" | ", cols.Select(M)) + " |\n|" + string.Concat(cols.Select(c => " --- |")) + "\n" + string.Concat(rows.Select(r => "| " + string.Join(" | ", cols.Select(c => M(Cell(r, c)))) + " |\n")), false); break;
                default: throw new InvalidOperationException("Use xlsx, csv, json or md.");
            }
            return new MadeFile { Name = SafeName(name, format), Bytes = b, About = rows.Count + (rows.Count == 1 ? " row" : " rows") + ", " + Core.Shell.Size(b.Length) };
        }

        static string Cell(JObject r, string c) => r[c]?.Type == JTokenType.Null ? "" : r[c]?.ToString() ?? "";
        static byte[] Utf8(string s, bool mark) { var b = new UTF8Encoding(false).GetBytes(s); return mark ? new byte[] { 0xEF, 0xBB, 0xBF }.Concat(b).ToArray() : b; } // Excel needs the mark to read accents
        static string Csv(string s)
        {
            // text from a website that starts like a formula would run when the file is opened in a spreadsheet
            if (s.Length > 0 && "=+-@\t\r".IndexOf(s[0]) >= 0 && !Regex.IsMatch(s, @"^[-+]?[\d.,]+%?$")) s = "'" + s; return s.IndexOfAny(new[] { ',', '"', '\n', '\r' }) >= 0 ? "\"" + s.Replace("\"", "\"\"") + "\"" : s;
        }

        /// <summary>A plain, valid Excel workbook. Cells are stored as text or numbers, never as formulas.</summary>
        static byte[] Xlsx(List<JObject> rows, List<string> cols)
        {
            string X(string s) { s = Regex.Replace(s, "[\\x00-\\x08\\x0b\\x0c\\x0e-\\x1f\\ufffe\\uffff]", ""); return SecurityElement.Escape(s.Length > 32000 ? s.Substring(0, 32000) : s); }
            string Col(int i) { var s = ""; for (i++; i > 0; i = (i - 1) / 26) s = (char)('A' + (i - 1) % 26) + s; return s; }
            var sheet = new StringBuilder("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><cols>");
            for (var i = 0; i < cols.Count; i++) sheet.Append("<col min=\"" + (i + 1) + "\" max=\"" + (i + 1) + "\" width=\"" + Math.Max(10, Math.Min(60, new[] { cols[i].Length }.Concat(rows.Take(200).Select(r => Cell(r, cols[i]).Length)).Max() + 2)) + "\" customWidth=\"1\"/>");
            sheet.Append("</cols><sheetData>"); void Row(int n, IEnumerable<string> cells, string style) { sheet.Append("<row r=\"" + n + "\">"); var i = 0; foreach (var c in cells) { var at = Col(i++) + n; if (style == "" && Regex.IsMatch(c, @"^-?(0|[1-9]\d{0,14})(\.\d{1,10})?$")) sheet.Append("<c r=\"" + at + "\"><v>" + c + "</v></c>"); else sheet.Append("<c r=\"" + at + "\" t=\"inlineStr\"" + style + "><is><t xml:space=\"preserve\">" + X(c) + "</t></is></c>"); } sheet.Append("</row>"); }
            Row(1, cols, " s=\"1\""); for (var i = 0; i < rows.Count; i++) Row(i + 2, cols.Select(c => Cell(rows[i], c)), ""); sheet.Append("</sheetData><autoFilter ref=\"A1:" + Col(cols.Count - 1) + (rows.Count + 1) + "\"/></worksheet>");
            var m = new MemoryStream(); using (var z = new ZipArchive(m, ZipArchiveMode.Create, true))
            {
                void Part(string path, string xml) { using (var w = new StreamWriter(z.CreateEntry(path).Open(), new UTF8Encoding(false))) w.Write(xml); } const string H = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
                Part("[Content_Types].xml", H + "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>");
                Part("_rels/.rels", H + "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>");
                Part("xl/workbook.xml", H + "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>");
                Part("xl/_rels/workbook.xml.rels", H + "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>");
                Part("xl/styles.xml", H + "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs><cellXfs count=\"2\"><xf fontId=\"0\" xfId=\"0\"/><xf fontId=\"1\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>");
                Part("xl/worksheets/sheet1.xml", sheet.ToString());
            }
            return m.ToArray();
        }
    }
}
