import {
  Combobox,
  ComboboxLabel,
  ComboboxInput,
  ComboboxTrigger,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxItem,
  ComboboxItemIndicator,
  ComboboxItemText,
  ComboboxList,
} from "@ui-sdk/react/combobox";
import { Check, ChevronDown } from "lucide-react";

export function ModelPicker({
  label,
  value,
  options,
  disabled,
  onChange,
  custom = false,
  local = false,
}: {
  label: string;
  value: string;
  options: string[];
  disabled: boolean;
  onChange: (value: string) => void;
  custom?: boolean;
  local?: boolean;
}) {
  const format = (id: string) =>
    !id
      ? "Provider default"
      : custom
        ? id
        : id === "xhigh"
          ? "Extra high"
          : id[0].toUpperCase() + id.slice(1);
  return (
    <Combobox<string>
      value={value || null}
      disabled={disabled}
      allowCustomValue={custom}
      autoHighlight
      itemToLabel={format}
      onValueChange={(next) => onChange(next?.trim() ?? "")}
    >
      <div className="vd-picker">
        <ComboboxLabel>{label}</ComboboxLabel>
        <div className="vd-picker-field">
          <ComboboxInput
            autoComplete="off"
            spellCheck={false}
            placeholder={
              local ? "Search or enter a model ID" : "Provider default"
            }
            onFocus={(e) => e.currentTarget.select()}
          />
          <ComboboxTrigger
            aria-label={"Show " + label.toLowerCase() + " options"}
          >
            <ChevronDown />
          </ComboboxTrigger>
        </div>
      </div>
      <ComboboxContent className="vd-picker-popup" sideOffset={5}>
        <ComboboxList>
          {[
            ...new Set([
              ...(local ? [] : [""]),
              ...options,
              ...(value ? [value] : []),
            ]),
          ].map((id) => (
            <ComboboxItem key={id} value={id} label={format(id)}>
              <ComboboxItemText>{format(id)}</ComboboxItemText>
              <ComboboxItemIndicator>
                <Check size={15} />
              </ComboboxItemIndicator>
            </ComboboxItem>
          ))}
        </ComboboxList>
        <ComboboxEmpty className="vd-picker-empty">
          {custom
            ? "Press Enter to use this exact model ID."
            : "No matching reasoning level."}
        </ComboboxEmpty>
      </ComboboxContent>
    </Combobox>
  );
}
