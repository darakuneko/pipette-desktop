import tseslint from '@typescript-eslint/eslint-plugin'
import tsparser from '@typescript-eslint/parser'

export default [
  {
    // The globs of scripts/ must match the include list of
    // tsconfig.scripts.json.
    files: ['scripts/script-vitest-config.ts', 'scripts/generate-language-manifest.ts', 'scripts/generate-tray-template-icon.ts', 'scripts/fake-drive/**/*.ts', 'scripts/fake-hub/**/*.ts', 'scripts/fake-notification/**/*.ts', 'scripts/fake-update/**/*.ts', 'scripts/update-manifest/**/*.ts', 'scripts/third-party-licenses/**/*.ts', 'scripts/pe-imports/**/*.ts', 'scripts/fake-server/**/*.ts', 'scripts/node-identity/**/*.ts', 'scripts/takeover-rehearsal/**/*.ts', 'e2e-gpui/**/*.ts'],
    languageOptions: {
      parser: tsparser,
      parserOptions: {
        ecmaVersion: 'latest',
        sourceType: 'module'
      }
    },
    plugins: {
      '@typescript-eslint': tseslint
    },
    rules: {
      ...tseslint.configs.recommended.rules,
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_', varsIgnorePattern: '^_' }]
    }
  },
  {
    ignores: ['dist/', 'node_modules/']
  }
]
