import 'package:flutter/material.dart';

import 'app/app.dart';
import 'core/config/env.dart';
import 'core/network/api_client.dart';
import 'features/auth/data/token_store.dart';

void main() {
  runApp(
    EduTracerApp(
      api: ApiClient(baseUrl: Env.apiBaseUrl),
      tokens: SecureTokenStore(),
    ),
  );
}
