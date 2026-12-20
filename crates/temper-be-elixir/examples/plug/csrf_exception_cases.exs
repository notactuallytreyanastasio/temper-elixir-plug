defmodule Consumer.CSRFExceptionTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.Exception, as: Generated

  for reference <- [
        Plug.CSRFProtection.InvalidCSRFTokenError,
        Plug.CSRFProtection.InvalidCrossOriginRequestError
      ] do
    test "#{inspect(reference)} keeps identity, message and status after consolidation" do
      reference = unquote(reference)
      generated = Module.concat(Temper, reference)
      assert Protocol.consolidated?(Generated)
      assert Protocol.consolidated?(Plug.Exception)
      assert generated.__struct__().plug_status === 403

      for opts <- [[], "override", [message: "other", plug_status: :conflict]] do
        expected = reference.exception(opts)
        actual = generated.exception(opts)
        assert is_exception(actual, generated)
        refute is_exception(actual, reference)
        assert Map.from_struct(actual) === Map.from_struct(expected)
        assert Exception.message(actual) === Exception.message(expected)
        assert_raise generated, Exception.message(expected), fn -> raise actual end

        for protocol <- [Generated, Plug.Exception] do
          assert protocol.status(actual) === Plug.Exception.status(expected)
          assert protocol.actions(actual) === Plug.Exception.actions(expected)
        end
      end
    end
  end
end
