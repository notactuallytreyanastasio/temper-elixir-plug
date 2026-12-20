defp temper_float_string(:temper_nan), do: "NaN"
defp temper_float_string(:temper_infinity), do: "Infinity"
defp temper_float_string(:temper_negative_infinity), do: "-Infinity"

# Temper uses plain notation for exponents -3 through 6. Keep the sign of
# zero and cut the fraction after 16 digits without rounding it again.
defp temper_float_string(value) when value == 0.0, do: :erlang.float_to_binary(value, [:short])

defp temper_float_string(value) do
  sign = if value < 0, do: "-", else: ""
  number = abs(value)
  {mantissa, power} =
    case :binary.split(:erlang.float_to_binary(number, [:short]), "e") do
      [text] -> {text, 0}
      [text, exponent] -> {text, :erlang.binary_to_integer(exponent)}
    end

  [whole, fraction] = :binary.split(mantissa, ".")
  significant = Elixir.String.trim_leading(whole <> fraction, "0")
  digits = Elixir.String.trim_trailing(significant, "0")
  exponent = power + byte_size(significant) - byte_size(fraction) - 1

  digits = temper_float_digits(number, digits, exponent - byte_size(digits) + 1)

  if exponent in -3..6 do
    {integer, decimal} =
      if exponent < 0 do
        {"0", :binary.copy("0", -exponent - 1) <> digits}
      else
        width = exponent + 1
        <<integer::binary-size(width), decimal::binary>> = Elixir.String.pad_trailing(digits, width, "0")
        {integer, decimal}
      end

    tail = if decimal == "", do: "0", else: binary_part(decimal, 0, min(16, byte_size(decimal)))
    sign <> integer <> "." <> tail
  else
    # The smallest subnormals can have just one shortest digit. Ask for
    # two significant digits to recover the nearest mantissa in that case.
    {text, power} =
      case digits do
        <<_>> ->
          [text, e] = :binary.split(:erlang.float_to_binary(number, scientific: 1), "e")
          {text, :erlang.binary_to_integer(e)}

        <<first, rest::binary>> ->
          {<<first, ?., rest::binary>>, exponent}
      end

    marker = if power < 0, do: "e", else: "e+"
    sign <> text <> marker <> :erlang.integer_to_binary(power)
  end
end

# OTP rounds shortest decimal ties to even. Rust's shortest formatter
# chooses the larger magnitude. Only adjust an exact lower midpoint.
defp temper_float_digits(number, digits, scale) do
  if rem(:binary.last(digits), 2) == 0 do
    {numerator, denominator} = Elixir.Float.ratio(number)
    lower = :erlang.binary_to_integer(digits)
    left = 2 * numerator * Elixir.Integer.pow(10, max(-scale, 0))
    right = (2 * lower + 1) * denominator * Elixir.Integer.pow(10, max(scale, 0))
    if left == right, do: :erlang.integer_to_binary(lower + 1), else: digits
  else
    digits
  end
end
