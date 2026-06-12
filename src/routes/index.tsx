import { createBrowserRouter, RouterProvider } from 'react-router-dom';
import App from '../App';
import HomePage from '../pages/HomePage';
import SettingsPage from '../pages/SettingsPage';
import ChatPage from '../pages/ChatPage';
import ToolbarPage from '../pages/ToolbarPage';

const router = createBrowserRouter([
  {
    path: '/',
    element: <App />,
    children: [
      {
        path: '',
        element: <HomePage />,
      },
      {
        path: 'settings',
        element: <SettingsPage />,
      },
    ],
  },
  {
    path: '/chat',
    element: <ChatPage />,
  },
  {
    path: '/toolbar',
    element: <ToolbarPage />,
  },
]);

export function RoutesProvider() {
  return <RouterProvider router={router} />;
}
