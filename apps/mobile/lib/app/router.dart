import 'package:go_router/go_router.dart';

import '../features/system/presentation/home_page.dart';

GoRouter buildRouter() => GoRouter(
  routes: [GoRoute(path: '/', builder: (context, state) => const HomePage())],
);
