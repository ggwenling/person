import tseslint from 'typescript-eslint'

export default tseslint.config(
  { ignores: ['dist/**', 'out/**', 'src-tauri/target/**', 'src-tauri/gen/**'] },
  ...tseslint.configs.recommended,
)
