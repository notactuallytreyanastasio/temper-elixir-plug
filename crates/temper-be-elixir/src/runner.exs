# Only the CLI installs this formatter. Running the generated .exs directly
# still uses ExUnit's stock formatter and exit status.
defmodule TemperCLI.ExUnitReporter do
  use GenServer

  @impl true
  def init(_opts), do: {:ok, {[], 0}}

  @impl true
  def handle_cast({:test_finished, test}, {cases, failures}) do
    name = escape(test.tags.temper_name)

    {failure, count} =
      case test.state do
        nil -> {"", failures}
        state -> {~s(<failure message="#{escape(reason(state))}"/>), failures + 1}
      end

    entry = ~s(  <testcase name="#{name}">#{failure}</testcase>\n)
    {:noreply, {[entry | cases], count}}
  end

  def handle_cast({:suite_finished, _}, {cases, failures} = state) do
    File.write!("test-results.xml", [
      ~s(<testsuite tests="#{length(cases)}" failures="#{failures}">\n),
      Enum.reverse(cases),
      "</testsuite>\n"
    ])

    {:noreply, state}
  end

  def handle_cast(_, state), do: {:noreply, state}

  defp reason({:failed, [{:error, %ExUnit.AssertionError{message: message}, _} | _]})
       when is_binary(message),
       do: message

  defp reason({:failed, [{kind, reason, stack} | _]}),
    do: Exception.format_banner(kind, reason, stack)

  defp reason(other), do: inspect(other)

  defp escape(text) do
    text
    |> String.replace("&", "&amp;")
    |> String.replace("<", "&lt;")
    |> String.replace(">", "&gt;")
    |> String.replace("\"", "&quot;")
    |> String.replace("\n", "&#10;")
    |> String.replace("\r", "&#13;")
    |> String.replace("\t", "&#9;")
  end
end

ExUnit.start(formatters: [TemperCLI.ExUnitReporter], seed: 0)
Code.require_file("test/main_test.exs")
