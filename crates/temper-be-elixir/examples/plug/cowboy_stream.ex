defmodule EchoOffers do
  defdelegate limit_upload(initial, limit, pending, advance, size), to: Temper.Middleware
  defdelegate catalog_replace(headers, tag, current, proposed), to: Temper.Middleware
  defdelegate catalog_not_modified(headers, tag), to: Temper.Middleware
  defdelegate offer_quality(headers, major, minor), to: Temper.Middleware
end

# The downstream app supplies the request-specific reads and writes.
# The generated Temper loop owns demand and stops on the first error.
defmodule EchoStream do
  def relay(conn, read, write) do
    Temper.Middleware.relay_body(
      {:ok, conn},
      read,
      write,
      &match?({:error, _}, &1),
      &match?({:more, _, _}, &1)
    )
  end

  def run(conn, produce, write) do
    {result, _state} =
      Temper.Middleware.stream_response(
        %{},
        3,
        produce,
        {:ok, conn},
        write,
        &match?({:ok, _}, &1)
      )

    result
  end
end

defmodule EchoProfile do
  def edit_status(text, current), do: Temper.Middleware.profile_edit_status(text, current)

  def valid?(text) do
    {error, _state} = Temper.Middleware.preferences_error(%{}, text)
    is_nil(error)
  end

  def encode(name, token, revision) do
    {body, _state} = Temper.Middleware.versioned_profile_json(%{}, name, token, revision)
    body
  end
end

# Plug.Parsers.JSON translates decoder exceptions to a parse error.
# Keep a schema mismatch as nil for the handler to distinguish from bad JSON.
defmodule EchoSubscription do
  def decode!(body) do
    {result, _state} = Temper.Middleware.subscription_json(%{}, body)
    result
  catch
    {:temper_bubble, _state} -> raise ArgumentError, "invalid subscription JSON"
  end
end

defmodule EchoCalendar do
  defdelegate anniversary(start, as_of), to: Temper.Middleware
end

defmodule EchoRange do
  def measure(conn, limit, read) do
    Temper.Middleware.measure_upload(
      {:more, 0, conn},
      limit,
      &match?({:more, _, _}, &1),
      fn {:more, _, current} -> read.(current) end,
      &elem(&1, 1)
    )
  end

  defdelegate upload_window(header, size), to: Temper.Middleware
end

defmodule EchoRelease do
  defdelegate release_fields(tag), to: Temper.Middleware
end
