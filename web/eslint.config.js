import react from 'eslint-plugin-react';
import hooks from 'eslint-plugin-react-hooks';
import globals from 'globals';

// Catches mistakes that the Vite build does not: undefined names, unused code and hook misuse.
export default [{
  files: ['src/**/*.{js,jsx}'],
  plugins: {react, 'react-hooks': hooks},
  languageOptions: {ecmaVersion: 2023, sourceType: 'module', globals: globals.browser, parserOptions: {ecmaFeatures: {jsx: true}}},
  settings: {react: {version: '18.3'}},
  rules: {
    'no-undef': 'error',
    'no-unused-vars': ['error', {args: 'none', varsIgnorePattern: '^React$'}],
    'no-unreachable': 'error',
    'no-dupe-keys': 'error',
    'react/jsx-uses-react': 'error',
    'react/jsx-uses-vars': 'error',
    'react/jsx-key': 'error',
    'react/jsx-no-undef': 'error',
    'react-hooks/rules-of-hooks': 'error',
  },
}];
