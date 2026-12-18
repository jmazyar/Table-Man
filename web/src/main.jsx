import React from 'react';
import {createRoot} from 'react-dom/client';
import App from './App';
import {session} from './lib/api';
import './style.css';

// The online demo starts signed in to its sample restaurant.
if (import.meta.env.VITE_DEMO && !session.token()) session.set('demo');

createRoot(document.getElementById('app')).render(<App/>);
