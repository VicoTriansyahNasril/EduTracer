import 'package:flutter/material.dart';

import 'app/app.dart';
import 'core/config/env.dart';
import 'core/network/api_client.dart';

void main() {
  final api = ApiClient(baseUrl: Env.apiBaseUrl);
  runApp(EduTracerApp(api: api));
}
