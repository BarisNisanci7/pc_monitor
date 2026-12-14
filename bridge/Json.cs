using System.Globalization;
using System.Text;

namespace PcmBridge
{
    /// <summary>Minimal JSON writer (culture-invariant numbers, escaped strings).</summary>
    internal sealed class Json
    {
        private readonly StringBuilder _sb = new StringBuilder(8192);
        private bool _needComma;

        public Json BeginObject() { Sep(); _sb.Append('{'); _needComma = false; return this; }
        public Json BeginObject(string key) { Key(key); _sb.Append('{'); _needComma = false; return this; }
        public Json Null(string key) { Key(key); _sb.Append("null"); _needComma = true; return this; }
        public Json EndObject() { _sb.Append('}'); _needComma = true; return this; }
        public Json BeginArray(string key) { Key(key); _sb.Append('['); _needComma = false; return this; }
        public Json EndArray() { _sb.Append(']'); _needComma = true; return this; }

        public Json Str(string key, string value)
        {
            Key(key);
            if (value == null) _sb.Append("null"); else Quote(value);
            _needComma = true;
            return this;
        }

        public Json Num(string key, float? value)
        {
            Key(key);
            if (value == null || float.IsNaN(value.Value) || float.IsInfinity(value.Value)) _sb.Append("null");
            else _sb.Append(value.Value.ToString("0.###", CultureInfo.InvariantCulture));
            _needComma = true;
            return this;
        }

        public Json Int(string key, long value)
        {
            Key(key);
            _sb.Append(value.ToString(CultureInfo.InvariantCulture));
            _needComma = true;
            return this;
        }

        public Json Bool(string key, bool value)
        {
            Key(key);
            _sb.Append(value ? "true" : "false");
            _needComma = true;
            return this;
        }

        public Json RawString(string value)
        {
            Sep();
            Quote(value);
            _needComma = true;
            return this;
        }

        public Json RawNumber(float value)
        {
            Sep();
            _sb.Append(value.ToString("0.###", CultureInfo.InvariantCulture));
            _needComma = true;
            return this;
        }

        private void Sep() { if (_needComma) _sb.Append(','); }

        private void Key(string key)
        {
            Sep();
            Quote(key);
            _sb.Append(':');
            _needComma = false;
        }

        private void Quote(string s)
        {
            _sb.Append('"');
            foreach (char c in s)
            {
                switch (c)
                {
                    case '"': _sb.Append("\\\""); break;
                    case '\\': _sb.Append("\\\\"); break;
                    case '\n': _sb.Append("\\n"); break;
                    case '\r': _sb.Append("\\r"); break;
                    case '\t': _sb.Append("\\t"); break;
                    default:
                        if (c < 0x20) _sb.Append("\\u").Append(((int)c).ToString("x4"));
                        else _sb.Append(c);
                        break;
                }
            }
            _sb.Append('"');
        }

        public override string ToString() => _sb.ToString();

        public static string Ok() => "{\"ok\":true}";

        public static string Error(string message)
        {
            var j = new Json();
            j.BeginObject().Bool("ok", false).Str("error", message).EndObject();
            return j.ToString();
        }
    }
}
