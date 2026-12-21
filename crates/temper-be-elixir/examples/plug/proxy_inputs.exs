defmodule Consumer.ProxyInputs do
  # Cowboy joins repeated fields before dispatch. Plug.Test keeps them
  # distinct, so a rule that requires one field can see different input.
  def chains(scheme, transport) do
    peer = "127.0.0.1"
    client = "2001:db8::17"
    host = {"x-forwarded-host", "shop.example.org"}
    proto = {"x-forwarded-proto", "https"}
    ip = {"x-forwarded-for", client}
    secure = [host, proto]
    public = "https://shop.example.org"
    original = if transport == :wire, do: "https://localhost", else: "https://internal.example"
    repeated_host = if transport == :wire, do: public <> ", other.example", else: original
    repeated_ip = if transport == :wire, do: client, else: peer
    unchanged = if scheme == :https, do: 200, else: 301

    [
      {"edge", [{"x-forwarded-for", client <> ", 192.0.2.1"} | secure], 200, public, client},
      {"edge", [ip, {"x-forwarded-for", "192.0.2.1"} | secure], 200, public, repeated_ip},
      {"edge", [{"x-forwarded-for", "unknown, " <> client} | secure], 200, public, peer},
      {"edge", [{"x-forwarded-for", "[2001:db8::17]:8080"} | secure], 200, public, peer},
      {"edge", [host, {"x-forwarded-host", "other.example"}, proto, ip], 200, repeated_host,
       client},
      {"edge", [{"x-forwarded-port", "8443, 443"}, ip | secure], 200, public, client},
      {"edge", [{"x-forwarded-port", "8443"}, {"x-forwarded-port", "443"}, ip | secure], 200,
       public, client},
      {"edge", [host, {"x-forwarded-proto", "https, http"}, ip], unchanged, public, client},
      {"edge", [host, proto, {"x-forwarded-proto", "http"}, ip], unchanged, public, client},
      {"edge", [host, {"x-forwarded-proto", "HTTPS"}, ip], unchanged, public, client},
      {"direct", [ip, {"x-forwarded-port", "8443"} | secure], unchanged, original, peer},
      {"edge", [ip, {"x-forwarded-port", "8443"} | secure], 200, public <> ":8443", client}
    ]
  end
end
