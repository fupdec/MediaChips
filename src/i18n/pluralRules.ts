type PluralRule = (choice: number, choicesLength: number) => number

/** vue-i18n's own rule, for messages that do not have exactly three forms. */
function defaultRule(choice: number, choicesLength: number): number {
  const n = Math.abs(choice)
  if (choicesLength === 2) return n === 1 ? 0 : 1
  return Math.min(n, choicesLength - 1, 2)
}

const isFew = (n: number) => n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 12 || n % 100 > 14)

/** `one | few | many` messages: "1 файл | 2 файла | 5 файлов". */
function slavicRule(isOne: (n: number) => boolean): PluralRule {
  return (choice, choicesLength) => {
    if (choicesLength !== 3) return defaultRule(choice, choicesLength)
    const n = Math.abs(choice)
    if (isOne(n)) return 0
    return isFew(n) ? 1 : 2
  }
}

/** Without these vue-i18n picks forms by the English rule, e.g. "42 файлов". */
export const pluralRules: Record<string, PluralRule> = {
  ru: slavicRule(n => n % 10 === 1 && n % 100 !== 11),
  pl: slavicRule(n => n === 1),
}
